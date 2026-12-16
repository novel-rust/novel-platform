//! `GET /api/reader/books` — 書庫列表

use actix_web::error::ResponseError;
use actix_web::{get, web, HttpResponse};
use serde::Deserialize;

use crate::db::{list_public_books, PublicBookFilter};
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::{BookSummaryDto, PaginatedDto};
use crate::AppState;

const VALID_STATUS: &[&str] = &[
    "all",
    "ongoing",
    "completed",
    "completed_half_year",
    "7day_update",
    "month_update",
];
const VALID_SORT: &[&str] = &["hot", "word_count", "latest", "collections"];

#[derive(Debug, Deserialize)]
pub struct ListBooksQuery {
    /// 標籤 id，可用逗號分隔多選（例如 `tag=1,2,3`）
    pub tag: Option<String>,
    /// 更新狀態篩選
    pub status: Option<String>,
    /// 只列出經典（`classic=1`）
    pub classic: Option<String>,
    /// 排序
    pub sort: Option<String>,
    pub page: Option<i32>,
    /// 前端以 camelCase 傳送
    #[serde(alias = "pageSize")]
    pub page_size: Option<i32>,
}

#[get("/books")]
async fn list_books_handler(
    state: web::Data<AppState>,
    query: web::Query<ListBooksQuery>,
) -> HttpResponse {
    let status = query
        .status
        .as_deref()
        .unwrap_or("all")
        .trim()
        .to_string();
    if !VALID_STATUS.contains(&status.as_str()) {
        return ApiError::bad_request(
            "status must be one of: all, ongoing, completed, completed_half_year, 7day_update, month_update",
        )
        .error_response();
    }

    let sort = query.sort.as_deref().unwrap_or("hot").trim().to_string();
    if !VALID_SORT.contains(&sort.as_str()) {
        return ApiError::bad_request(
            "sort must be one of: hot, word_count, latest, collections",
        )
        .error_response();
    }

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 60);

    let tag_ids: Vec<i32> = query
        .tag
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter_map(|s| s.trim().parse::<i32>().ok())
        .take(20)
        .collect();

    let filter = PublicBookFilter {
        tag_ids,
        status,
        sort,
        page,
        page_size,
        has_chapters: false,
        classic_only: matches!(
            query.classic.as_deref(),
            Some("1") | Some("true") | Some("yes")
        ),
    };

    match list_public_books(&state.db, &filter).await {
        Ok((rows, total)) => {
            let items: Vec<BookSummaryDto> =
                rows.into_iter().map(BookSummaryDto::from_row).collect();
            HttpResponse::Ok().json(PaginatedDto::new(items, page, page_size, total))
        }
        Err(e) => {
            log::error!("list_public_books failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_books_handler);
}
