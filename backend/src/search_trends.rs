//! 搜尋趨勢與導航欄推薦詞
//!
//! 流程：
//! 1. 每次讀者搜尋 → Redb `search_stats` 以「日期 + 關鍵字」累計次數（保留兩天）。
//! 2. 每日第一次請求推薦詞 → 統計「前一天」Top 10，存入 Moka（key 含日期，TTL 24h）。
//! 3. 前一日不足 10 條（或完全沒有）→ 從 SQLite 隨機抽書名補足。
//! 4. 前端當天只請求一次，之後使用 localStorage 快取。

use std::error::Error;

use chrono::{Duration, Utc};

use crate::db::search::to_traditional;
use crate::kv::{KvRepos, RedbStore};
use crate::stats::time_buckets::cst_offset;
use crate::AppState;

/// 每日推薦詞數量
pub const TOP_N: usize = 10;

fn cst_day(offset_days: i64) -> String {
    let date = (Utc::now() + Duration::days(offset_days)).with_timezone(&cst_offset());
    date.format("%Y-%m-%d").to_string()
}

/// 今天（東八區，`YYYY-MM-DD`）
pub fn today_cst() -> String {
    cst_day(0)
}

fn normalize_keyword(raw: &str) -> Option<String> {
    let traditional = to_traditional(raw.trim());
    let collapsed = traditional.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() || collapsed.chars().count() > 50 {
        return None;
    }
    Some(collapsed)
}

/// 記錄一次搜尋（非阻塞；寫入失敗僅記錄 warning，不影響搜尋結果）。
pub fn record_search(redb: RedbStore, raw_keyword: String) {
    let Some(keyword) = normalize_keyword(&raw_keyword) else {
        return;
    };
    let day = today_cst();
    tokio::task::spawn_blocking(move || {
        let repos = KvRepos::new(&redb);
        if let Err(e) = repos.search_stats.increment(&day, &keyword) {
            log::warn!("record search keyword failed: {e}");
        }
    });
}

/// 取得今日導航欄推薦詞（前一日 Top 10，不足則以隨機書名補足）。
pub async fn get_suggestions(
    state: &AppState,
) -> Result<Vec<String>, Box<dyn Error + Send + Sync>> {
    let yesterday = cst_day(-1);
    let cache_key = format!("search:suggestions:{yesterday}");

    if let Some(cached) = state.cache.get_search_suggestions(&cache_key).await {
        if let Ok(items) = serde_json::from_str::<Vec<String>>(&cached) {
            if !items.is_empty() {
                return Ok(items);
            }
        }
    }

    // 從 Redb 統計前一日 Top 10（同一個 blocking 任務內完成，順便清理過期資料）
    let redb = state.redb.clone();
    let day = yesterday.clone();
    let mut items = tokio::task::spawn_blocking(
        move || -> Result<Vec<String>, Box<dyn Error + Send + Sync>> {
            let repos = KvRepos::new(&redb);
            let mut rows = repos.search_stats.list_day(&day)?;
            // 次數高者優先；同次數時依關鍵字排序，維持穩定結果
            rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            // 只保留今天與前一日（最近兩天）
            let _ = repos.search_stats.prune_before(&day);
            Ok(rows.into_iter().take(TOP_N).map(|(k, _)| k).collect())
        },
    )
    .await??;

    // 不足 10 條 → 從 SQLite 隨機抽書名補足
    if items.len() < TOP_N {
        let limit = ((TOP_N - items.len()) * 5).max(30) as i64;
        let titles: Vec<String> = sqlx::query_scalar(
            "SELECT title FROM books WHERE is_hidden = 0 AND title <> '' ORDER BY RANDOM() LIMIT ?1",
        )
        .bind(limit)
        .fetch_all(&state.db)
        .await?;

        for title in titles {
            if items.len() >= TOP_N {
                break;
            }
            let title = title.trim().to_string();
            if !title.is_empty() && !items.contains(&title) {
                items.push(title);
            }
        }
    }

    if let Ok(json) = serde_json::to_string(&items) {
        state.cache.set_search_suggestions(&cache_key, json).await;
    }

    Ok(items)
}
