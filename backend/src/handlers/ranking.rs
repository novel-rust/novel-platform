//! 排行榜 API
//!
//! - API-09: `GET /api/rankings` — 從 Redb KV 回傳排行榜
//!   支援 `type` 參數：weekly / daily / monthly（預設 weekly）
//!
//! 錯誤回傳一律使用 `ApiError`（E-02 統一 `{error, message}` 形狀）。

use actix_web::{get, web, HttpResponse};
use actix_web::error::ResponseError;
use crate::cache::rankings_key;
use crate::handlers::error::ApiError;
use crate::kv::KvRepos;
use crate::AppState;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct RankingsQuery {
    #[serde(default = "default_rank_type")]
    rank_type: String,
    limit: Option<i32>,
}

fn default_rank_type() -> String {
    "weekly".to_string()
}

// ---------------------------------------------------------------------------
// API-09: GET /api/rankings
// ---------------------------------------------------------------------------

#[get("/rankings")]
async fn get_rankings_handler(
    state: web::Data<AppState>,
    query: web::Query<RankingsQuery>,
) -> HttpResponse {
    let repos = KvRepos::new(&state.redb);
    let cache_key = rankings_key(&query.rank_type);

    // C-02：先查 Moka 熱門書快取（命中不查 Redb/SQLite）
    if let Some(cached) = state.cache.get_hot_books(&cache_key).await {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&cached) {
            let result = if let Some(limit) = query.limit {
                if let Some(arr) = value.as_array() {
                    serde_json::json!(arr.iter().take(limit as usize).collect::<Vec<_>>())
                } else {
                    value
                }
            } else {
                value
            };
            return HttpResponse::Ok().json(result);
        }
        // 解析失敗視為未命中，繼續往下查
    }

    // 再查 Redb KV 快取
    match repos.rankings.get_rank(&cache_key) {
        Ok(Some(json_str)) => {
            // 如果已有 JSON 字串，直接回傳
            match serde_json::from_str::<serde_json::Value>(&json_str) {
                Ok(value) => {
                    let result = if let Some(limit) = query.limit {
                        if let Some(arr) = value.as_array() {
                            serde_json::json!(arr.iter().take(limit as usize).collect::<Vec<_>>())
                        } else {
                            value
                        }
                    } else {
                        value
                    };
                    return HttpResponse::Ok().json(result);
                }
                Err(_) => {
                    // JSON 解析失敗，視為快取未命中，重新查詢
                }
            }
        }
        Ok(None) => {
            // 快取未命中
        }
        Err(e) => {
            log::error!("rankings kv read failed: {}", e);
        }
    }

    // 快取未命中時，從 SQLite 查詢書籍並生成排行榜（依更新時間降冪取前 N）
    match crate::db::list_books(&state.db, 100, 0).await {
        Ok(books) => {
            let limit_applied = if let Some(limit) = query.limit {
                limit.min(books.len() as i32) as usize
            } else {
                books.len()
            };
            let top_books: Vec<_> = books.into_iter().take(limit_applied).collect();

            // 加入排名欄位並序列化
            let ranked: Vec<serde_json::Value> = top_books
                .into_iter()
                .enumerate()
                .map(|(i, book)| {
                    serde_json::json!({
                        "rank": i + 1,
                        "id": book.id,
                        "title": book.title,
                        "author": book.author,
                        "cover": book.cover,
                        "status": book.status,
                        "word_count": book.word_count,
                        "updated_at": book.updated_at,
                    })
                })
                .collect();

            let json_str = serde_json::to_string(&ranked).unwrap_or_default();

            // C-03：寫回 Moka（TTL 30 分鐘）與 Redb KV 快取
            state.cache.set_hot_books(&cache_key, json_str.clone()).await;
            let _ = repos.rankings.set_rank(&cache_key, &json_str);

            HttpResponse::Ok().json(ranked)
        }
        Err(e) => {
            log::error!("rankings db query failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(get_rankings_handler);
}
