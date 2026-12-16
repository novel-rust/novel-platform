//! 讀者端多維度書籍統計 API
//!
//! - `GET /api/reader/books/{public_id}/stats` — 單書 12 維統計（views/favs/votes × day/week/month/total）
//! - `GET /api/reader/stats/rankings?metric=&period=&limit=` — 多維度排行榜
//!
//! 讀取時將 SQLite 持久化基數（經當前東八區時間桶校正）與記憶體未落盤增量即時相加。

use actix_web::error::ResponseError;
use actix_web::{get, post, web, HttpResponse};
use serde::{Deserialize, Serialize};

use crate::db::reader_repository::get_public_book_by_public_id;
use crate::db::repository::{
    book_shelf_entry_exists, has_book_vote_today, increment_book_recommend_count, insert_book_vote,
};
use crate::handlers::auth_guard::MemberUser;
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::iso8601;
use crate::stats::repository::{query_rankings, RankingFilter, StatMetric, StatPeriod};
use crate::stats::{current_buckets_cst, MergedBookStats};
use crate::AppState;

// ---------------------------------------------------------------------------
// GET /api/reader/books/{public_id}/stats
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BookStatsResponse {
    /// 對外公開 ID（與讀者端契約一致，使用 public_id 字串）
    book_id: String,
    #[serde(flatten)]
    stats: MergedBookStats,
}

#[get("/books/{book_id}/stats")]
async fn get_book_stats_handler(
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let public_id = path.into_inner();
    let book = match get_public_book_by_public_id(&state.db, public_id).await {
        Ok(Some(book)) => book,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("get public book failed: {e}");
            return ApiError::from(e).error_response();
        }
    };

    match state.stats.book_stats(&state.db, book.id).await {
        Ok(merged) => HttpResponse::Ok().json(BookStatsResponse {
            book_id: book.public_id.to_string(),
            stats: merged,
        }),
        Err(e) => {
            log::error!("book stats query failed: {e}");
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/reader/stats/rankings
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatsRankingsQuery {
    /// views / favs / votes（預設 views）
    metric: Option<String>,
    /// day / week / month / total（預設 total）
    period: Option<String>,
    /// 回傳筆數（預設 20，上限 100）
    limit: Option<i32>,
    /// 僅回傳指定狀態（ongoing / completed，如完結榜）。
    status: Option<String>,
    /// 僅回傳最近 N 天內有更新的書籍（如新書榜 30 天）。
    new_within_days: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RankedStatDto {
    rank: i32,
    id: String,
    title: String,
    author: String,
    cover: Option<String>,
    description: Option<String>,
    status: String,
    is_adult: bool,
    word_count: i64,
    updated_at: String,
    metric: i64,
}

#[get("/stats/rankings")]
async fn get_stats_rankings_handler(
    state: web::Data<AppState>,
    query: web::Query<StatsRankingsQuery>,
) -> HttpResponse {
    let metric = match query.metric.as_deref().unwrap_or("views").trim() {
        s => match StatMetric::parse(s) {
            Some(m) => m,
            None => {
                return ApiError::bad_request("metric must be one of: views, favs, votes")
                    .error_response()
            }
        },
    };

    let period = match query.period.as_deref().unwrap_or("total").trim() {
        s => match StatPeriod::parse(s) {
            Some(p) => p,
            None => {
                return ApiError::bad_request("period must be one of: day, week, month, total")
                    .error_response()
            }
        },
    };

    let limit = query.limit.unwrap_or(20).clamp(1, 100);

    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .and_then(|s| match s.as_str() {
            "ongoing" | "completed" => Some(s),
            _ => None,
        });

    let filter = RankingFilter {
        status,
        updated_within_days: query.new_within_days.filter(|&d| d > 0),
    };

    match query_rankings(&state.db, metric, period, limit, &filter).await {
        Ok(rows) => {
            let items: Vec<RankedStatDto> = rows
                .into_iter()
                .enumerate()
                .map(|(index, row)| RankedStatDto {
                    rank: index as i32 + 1,
                    id: row.public_id.unwrap_or(row.id as i64).to_string(),
                    title: row.title,
                    author: row.author,
                    cover: row.cover,
                    description: row.description,
                    status: row.status,
                    is_adult: row.is_adult,
                    word_count: row.word_count,
                    updated_at: iso8601(&row.updated_at),
                    metric: row.metric_value,
                })
                .collect();
            HttpResponse::Ok().json(items)
        }
        Err(e) => {
            log::error!("stats rankings query failed: {e}");
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// POST /api/reader/books/{public_id}/vote
// 留下心動（推薦）：登入會員每本書每天限一次。
// ---------------------------------------------------------------------------

#[post("/books/{book_id}/vote")]
async fn vote_book_handler(
    state: web::Data<AppState>,
    member: MemberUser,
    path: web::Path<i64>,
) -> HttpResponse {
    let public_id = path.into_inner();
    let book = match get_public_book_by_public_id(&state.db, public_id).await {
        Ok(Some(book)) => book,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("vote: get public book failed: {e}");
            return ApiError::from(e).error_response();
        }
    };

    let day_key = current_buckets_cst().day_key;

    // 以 (user_id, book_id, day_key) 唯一約束保證每人每書每天僅一次。
    match insert_book_vote(&state.db, member.user_id, book.id, day_key).await {
        Ok(false) => HttpResponse::Ok().json(serde_json::json!({
            "ok": false,
            "already": true,
        })),
        Ok(true) => {
            state
                .stats
                .record_vote(book.id, &format!("m:{}", member.user_id))
                .await;
            let recommend_count = increment_book_recommend_count(&state.db, book.id)
                .await
                .ok()
                .flatten();
            HttpResponse::Ok().json(serde_json::json!({
                "ok": true,
                "already": false,
                "recommendCount": recommend_count,
            }))
        }
        Err(e) => {
            log::error!("vote: insert book vote failed: {e}");
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/reader/books/{public_id}/vote-status
// 查詢登入會員今日是否已對本書留下心動（供前端刷新後禁用按鈕）。
// ---------------------------------------------------------------------------

#[get("/books/{book_id}/vote-status")]
async fn vote_status_handler(
    state: web::Data<AppState>,
    member: MemberUser,
    path: web::Path<i64>,
) -> HttpResponse {
    let public_id = path.into_inner();
    let book = match get_public_book_by_public_id(&state.db, public_id).await {
        Ok(Some(book)) => book,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("vote-status: get public book failed: {e}");
            return ApiError::from(e).error_response();
        }
    };

    let day_key = current_buckets_cst().day_key;
    match has_book_vote_today(&state.db, member.user_id, book.id, day_key).await {
        Ok(voted_today) => HttpResponse::Ok().json(serde_json::json!({
            "votedToday": voted_today,
        })),
        Err(e) => {
            log::error!("vote-status query failed: {e}");
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/reader/books/{public_id}/shelf-status
// 查詢登入會員是否已將本書收入私藏（供前端切換「收入私藏 / 取消私藏」）。
// ---------------------------------------------------------------------------

#[get("/books/{book_id}/shelf-status")]
async fn shelf_status_handler(
    state: web::Data<AppState>,
    member: MemberUser,
    path: web::Path<i64>,
) -> HttpResponse {
    let public_id = path.into_inner();
    let book = match get_public_book_by_public_id(&state.db, public_id).await {
        Ok(Some(book)) => book,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("shelf-status: get public book failed: {e}");
            return ApiError::from(e).error_response();
        }
    };

    match book_shelf_entry_exists(&state.db, member.user_id, book.id).await {
        Ok(in_shelf) => HttpResponse::Ok().json(serde_json::json!({ "inShelf": in_shelf })),
        Err(e) => {
            log::error!("shelf-status query failed: {e}");
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(get_book_stats_handler)
        .service(get_stats_rankings_handler)
        .service(vote_book_handler)
        .service(vote_status_handler)
        .service(shelf_status_handler);
}
