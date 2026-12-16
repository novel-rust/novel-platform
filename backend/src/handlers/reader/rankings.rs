//! `GET /api/reader/rankings` — 前台排行榜

use actix_web::error::ResponseError;
use actix_web::{get, web, HttpResponse};
use serde::Deserialize;

use crate::db::list_public_rankings;
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::{BookSummaryDto, PaginatedDto, RankedBookDto};
use crate::AppState;

const VALID_TYPES: &[&str] = &["recommend", "new", "click", "completed"];
const VALID_PERIODS: &[&str] = &["weekly", "monthly", "all"];

#[derive(Debug, Deserialize)]
pub struct RankingsQuery {
    /// recommend / new / click / completed
    #[serde(rename = "type", alias = "rankType")]
    pub kind: Option<String>,
    /// weekly / monthly / all
    pub period: Option<String>,
    pub page: Option<i32>,
    #[serde(alias = "pageSize")]
    pub page_size: Option<i32>,
}

#[get("/rankings")]
async fn list_rankings_handler(
    state: web::Data<AppState>,
    query: web::Query<RankingsQuery>,
) -> HttpResponse {
    let kind = query
        .kind
        .as_deref()
        .unwrap_or("recommend")
        .trim()
        .to_string();
    if !VALID_TYPES.contains(&kind.as_str()) {
        return ApiError::bad_request(
            "type must be one of: recommend, new, click, completed",
        )
        .error_response();
    }

    let period = query
        .period
        .as_deref()
        .unwrap_or("weekly")
        .trim()
        .to_string();
    if !VALID_PERIODS.contains(&period.as_str()) {
        return ApiError::bad_request("period must be one of: weekly, monthly, all")
            .error_response();
    }

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 60);

    match list_public_rankings(&state.db, &kind, &period, page, page_size).await {
        Ok((rows, total)) => {
            let base_rank = (page - 1) * page_size;
            let items: Vec<RankedBookDto> = rows
                .into_iter()
                .enumerate()
                .map(|(index, row)| {
                    let metric = row.metric.unwrap_or(0);
                    RankedBookDto {
                        book: BookSummaryDto::from_row(row),
                        rank: base_rank + index as i32 + 1,
                        metric,
                    }
                })
                .collect();
            HttpResponse::Ok().json(PaginatedDto::new(items, page, page_size, total))
        }
        Err(e) => {
            log::error!("list_public_rankings failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_rankings_handler);
}
