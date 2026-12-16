//! `GET /api/reader/for-you` — 個人化「猜你喜歡」
//!
//! 混合推薦（無 ML 依賴）：
//! 1. 從 SQLite 取近期閱讀（`reading_history`）與書架（`book_shelves`）作為畫像。
//! 2. 以共用標籤召回候選書，排除已讀／已收藏。
//! 3. `crate::recommendation` 以標籤相似度、作者／分類匹配、熱度與新鮮度精排。
//! 4. 結果快取於 Moka（key 不含 limit，命中後切片）。
//!
//! 未登入、全新會員或查詢失敗時，降級為全站熱榜（與改動前行為一致）。

use std::collections::{HashMap, HashSet};

use actix_web::error::ResponseError;
use actix_web::{get, web, HttpResponse};
use rand::seq::SliceRandom;
use serde::Deserialize;

use crate::cache::for_you_key;
use crate::db::reader_repository::{
    list_bookshelf_signals, list_public_books, list_public_books_by_ids, list_reading_signals,
    recall_public_books_by_tags, PublicBookFilter, PublicBookRow,
};
use crate::handlers::auth_guard::OptionalMember;
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::BookSummaryDto;
use crate::recommendation::{
    build_profile, rank_candidates, read_signal_weight, shelf_signal_weight, BehaviorSignal,
    CandidateBook, ProfileBook,
};
use crate::AppState;

/// 首頁「猜你喜歡」預設本數。
const DEFAULT_LIMIT: i32 = 14;
/// 單次最多回傳本數（快取固定算到上限）。
const MAX_LIMIT: i32 = 30;
/// 個人化結果不足此數時，從已讀紀錄隨機補足（實際補足上限仍受 `limit` 約束）。
const MIN_RECOMMENDATIONS: usize = 12;
/// 建立畫像時最多載入的書籍數（近期訊號優先）。
const PROFILE_BOOK_LIMIT: usize = 40;
/// 召回用的最近種子書數量。
const RECENT_SEEDS: usize = 5;
/// SQLite 參數上限約 999，排除清單最多 900 筆。
const MAX_EXCLUSIONS: usize = 900;

#[derive(Debug, Deserialize)]
struct ForYouQuery {
    limit: Option<i32>,
}

#[get("/for-you")]
async fn get_for_you(
    optional: OptionalMember,
    state: web::Data<AppState>,
    query: web::Query<ForYouQuery>,
) -> HttpResponse {
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);

    if let Some(member) = optional.0 {
        let cache_key = for_you_key(member.user_id);
        // 不足 12 條時以已讀紀錄補足；請求本身小於 12 時不超過 limit
        let target = (limit as usize).min(MIN_RECOMMENDATIONS);

        let mut items: Option<Vec<BookSummaryDto>> = state
            .cache
            .get_for_you(&cache_key)
            .await
            .and_then(|cached| serde_json::from_str::<Vec<BookSummaryDto>>(&cached).ok())
            .map(|items| truncate(items, limit));

        if items.is_none() {
            match compute_recommendations(&state, member.user_id, MAX_LIMIT).await {
                Ok(Some(rows)) => {
                    let list: Vec<BookSummaryDto> =
                        rows.into_iter().map(BookSummaryDto::from_row).collect();
                    if let Ok(json) = serde_json::to_string(&list) {
                        state.cache.set_for_you(&cache_key, json).await;
                    }
                    items = Some(truncate(list, limit));
                }
                // 冷啟動：不寫快取，使用者一有閱讀／收藏行為就能立即個人化
                Ok(None) => {}
                Err(e) => {
                    log::error!("for-you personalized query failed: {}", e);
                }
            }
        }

        if let Some(mut list) = items {
            if list.len() < target {
                fill_from_read_history(&state, member.user_id, &mut list, target).await;
            }
            return HttpResponse::Ok().json(list);
        }
    }

    match hot_books(&state, limit).await {
        Ok(rows) => {
            let items: Vec<BookSummaryDto> =
                rows.into_iter().map(BookSummaryDto::from_row).collect();
            HttpResponse::Ok().json(items)
        }
        Err(e) => {
            log::error!("for-you fallback hot list failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

fn truncate<T>(mut items: Vec<T>, limit: i32) -> Vec<T> {
    items.truncate(limit.max(0) as usize);
    items
}

async fn hot_books(state: &AppState, limit: i32) -> Result<Vec<PublicBookRow>, sqlx::Error> {
    let filter = PublicBookFilter {
        sort: "hot".to_string(),
        page: 1,
        page_size: limit.clamp(1, 60),
        ..Default::default()
    };
    list_public_books(&state.db, &filter)
        .await
        .map(|(rows, _)| rows)
}

/// 回傳 `None` 代表冷啟動（無可用畫像）。
async fn compute_recommendations(
    state: &AppState,
    user_id: i32,
    limit: i32,
) -> Result<Option<Vec<PublicBookRow>>, sqlx::Error> {
    let reads = list_reading_signals(&state.db, user_id, 900).await?;
    let shelf = list_bookshelf_signals(&state.db, user_id, 100).await?;

    // 同一本書可能同時在書架與閱讀歷史，取較強訊號（書架 5 > 讀過半 3 > 讀過 1）。
    let mut weights: HashMap<i32, f64> = HashMap::new();
    for row in &reads {
        let weight = read_signal_weight(row.progress, row.age_days);
        let entry = weights.entry(row.book_id).or_insert(0.0);
        if weight > *entry {
            *entry = weight;
        }
    }
    for row in &shelf {
        let weight = shelf_signal_weight(row.age_days);
        let entry = weights.entry(row.book_id).or_insert(0.0);
        if weight > *entry {
            *entry = weight;
        }
    }

    if weights.is_empty() {
        return Ok(None);
    }

    let mut signals: Vec<BehaviorSignal> = weights
        .into_iter()
        .map(|(book_id, weight)| BehaviorSignal { book_id, weight })
        .collect();
    signals.sort_by(|a, b| {
        b.weight
            .total_cmp(&a.weight)
            .then_with(|| a.book_id.cmp(&b.book_id))
    });

    // 只載入前 N 本建立畫像（近期訊號優先；已刪除／隱藏的書會被略過）。
    let profile_ids: Vec<i32> = signals
        .iter()
        .take(PROFILE_BOOK_LIMIT)
        .map(|signal| signal.book_id)
        .collect();
    let profile_rows = list_public_books_by_ids(&state.db, &profile_ids).await?;
    let profile_books: Vec<ProfileBook> = profile_rows.iter().map(profile_book_from_row).collect();
    let profile = build_profile(&signals, &profile_books);

    if profile.is_empty() {
        return Ok(None);
    }

    let seed_ids: Vec<i32> = signals
        .iter()
        .take(RECENT_SEEDS)
        .map(|signal| signal.book_id)
        .collect();

    // 排除清單以書架優先（書架最多 100 筆，必定保留），其後補上近期閱讀；
    // SQLite 參數上限約 999，因此整體截斷在 900。
    let mut exclude: Vec<i32> = shelf
        .iter()
        .map(|row| row.book_id)
        .chain(reads.iter().map(|row| row.book_id))
        .collect();
    exclude.sort_unstable();
    exclude.dedup();
    exclude.truncate(MAX_EXCLUSIONS);

    let recall_limit = (limit * 5).clamp(60, 200);
    let mut rows =
        recall_public_books_by_tags(&state.db, &seed_ids, &exclude, recall_limit).await?;

    // 標籤召回的候選不足時，以全站熱榜補齊（避免冷門標籤導致清單過短）。
    let target = (limit as usize) * 3;
    if rows.len() < target {
        let excluded: HashSet<i32> = exclude.iter().copied().collect();
        let mut seen: HashSet<i32> = rows.iter().map(|row| row.id).collect();
        for row in hot_books(state, 60).await? {
            if rows.len() >= target {
                break;
            }
            if excluded.contains(&row.id) || !seen.insert(row.id) {
                continue;
            }
            rows.push(row);
        }
    }

    let candidates: Vec<CandidateBook> = rows.iter().map(candidate_from_row).collect();
    let ordered = rank_candidates(&profile, &candidates, limit as usize);

    let mut by_id: HashMap<i32, PublicBookRow> = rows.into_iter().map(|row| (row.id, row)).collect();
    let result: Vec<PublicBookRow> = ordered
        .into_iter()
        .filter_map(|book_id| by_id.remove(&book_id))
        .collect();

    if result.is_empty() {
        return Ok(None);
    }
    Ok(Some(result))
}

/// 個人化結果不足 12 條時，從已讀紀錄隨機抽取仍可見的書補足。
///
/// 已讀書在召回階段會被排除，只有當「可見且未讀」的書不足時才會走到這裡；
/// 補足結果不寫入快取，讓每次請求的隨機補位可以不同。
async fn fill_from_read_history(
    state: &AppState,
    user_id: i32,
    items: &mut Vec<BookSummaryDto>,
    target: usize,
) {
    let needed = target.saturating_sub(items.len());
    if needed == 0 {
        return;
    }

    let reads = match list_reading_signals(&state.db, user_id, 900).await {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("for-you read fill query failed: {}", e);
            return;
        }
    };
    if reads.is_empty() {
        return;
    }

    let read_ids: Vec<i32> = reads.iter().map(|row| row.book_id).collect();
    let rows = match list_public_books_by_ids(&state.db, &read_ids).await {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("for-you read fill book lookup failed: {}", e);
            return;
        }
    };

    // 防禦性去重：正常情況下已讀書不會出現在推薦結果中
    let existing: HashSet<String> = items.iter().map(|item| item.id.clone()).collect();
    let mut pool: Vec<PublicBookRow> = rows
        .into_iter()
        .filter(|row| !existing.contains(&row.public_id.to_string()))
        .collect();

    pool.shuffle(&mut rand::thread_rng());

    items.extend(
        pool.into_iter()
            .take(needed)
            .map(BookSummaryDto::from_row),
    );
}

fn profile_book_from_row(row: &PublicBookRow) -> ProfileBook {
    ProfileBook {
        book_id: row.id,
        author: row.author.clone(),
        category: row.category.clone(),
        tags: split_tag_names(row.tag_names.clone()),
    }
}

fn candidate_from_row(row: &PublicBookRow) -> CandidateBook {
    CandidateBook {
        book_id: row.id,
        author: row.author.clone(),
        category: row.category.clone(),
        tags: split_tag_names(row.tag_names.clone()),
        views: row.view_count,
        favorites: row.favorite_count,
        votes: row.recommend_count,
        age_days: age_days_from_datetime(&row.updated_at),
    }
}

/// `book_select` 以 char(31) 串接標籤名稱。
fn split_tag_names(raw: Option<String>) -> Vec<String> {
    raw.unwrap_or_default()
        .split('\u{1f}')
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(str::to_string)
        .collect()
}

/// `books.updated_at` 為 SQLite `datetime('now')`（UTC，`YYYY-MM-DD HH:MM:SS`）。
fn age_days_from_datetime(value: &str) -> f64 {
    let trimmed = value.trim().trim_end_matches('Z');
    let parsed = chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| chrono::NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S"));

    match parsed {
        Ok(datetime) => {
            let seconds = (chrono::Utc::now().naive_utc() - datetime).num_seconds();
            seconds.max(0) as f64 / 86_400.0
        }
        // 無法解析時視為舊書，不給新鮮度加成
        Err(_) => 3_650.0,
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(get_for_you);
}
