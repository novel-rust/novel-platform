//! 搜尋 API
//!
//! - API-07: `GET /api/search?q=...` — 從 SQLite 模糊匹配書名/作者
//!
//! 錯誤回傳一律使用 `ApiError`（E-02 統一 `{error, message}` 形狀）。

use actix_web::{get, web, HttpResponse};
use actix_web::error::ResponseError;
use crate::handlers::error::ApiError;
use crate::AppState;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct SearchQuery {
    q: Option<String>,
    limit: Option<i32>,
}

// ---------------------------------------------------------------------------
// API-07: GET /api/search
// ---------------------------------------------------------------------------

#[get("/search")]
async fn search_handler(
    state: web::Data<AppState>,
    query: web::Query<SearchQuery>,
) -> HttpResponse {
    let keyword = query.q.as_deref().unwrap_or("").trim().to_string();
    if keyword.is_empty() {
        return ApiError::bad_request("query parameter 'q' is required").error_response();
    }

    let limit = query.limit.unwrap_or(20).clamp(1, 100);
    let like = format!("%{}%", keyword);

    // 模糊匹配書名或作者
    let result = sqlx::query_as::<_, crate::db::models::Book>(
        "SELECT * FROM books WHERE title LIKE ?1 OR author LIKE ?1 ORDER BY updated_at DESC LIMIT ?2",
    )
    .bind(&like)
    .bind(limit)
    .fetch_all(&state.db)
    .await;

    match result {
        Ok(books) => HttpResponse::Ok().json(books),
        Err(e) => {
            log::error!("search failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(search_handler);
}
