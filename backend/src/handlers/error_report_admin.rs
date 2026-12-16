//! 後台錯誤回報管理 API
//!
//! - `GET /api/error-reports` — 列表（可依狀態篩選）
//! - `PATCH /api/error-reports/{id}` — 更新處理狀態
//! - `DELETE /api/error-reports/{id}` — 刪除

use actix_web::error::ResponseError;
use actix_web::{delete, get, patch, web, HttpResponse};
use serde::{Deserialize, Serialize};

use crate::db::repository::{
    create_messages, delete_error_report, get_error_report, list_error_reports,
    update_error_report_status,
};
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::{iso8601, PaginatedDto};
use crate::AppState;

const VALID_STATUS: &[&str] = &["pending", "resolved"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    status: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ErrorReportDto {
    id: i32,
    book_id: i32,
    chapter_id: Option<i32>,
    book_public_id: Option<i64>,
    chapter_public_id: Option<i64>,
    book_title: String,
    chapter_title: String,
    chapter_num: Option<i32>,
    reason: String,
    status: String,
    user_id: Option<i32>,
    created_at: String,
}

#[get("/error-reports")]
async fn list_error_reports_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    query: web::Query<ListQuery>,
) -> HttpResponse {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let status = query
        .status
        .as_deref()
        .map(str::trim)
        .filter(|s| VALID_STATUS.contains(s));

    match list_error_reports(
        &state.db,
        status,
        page_size,
        (page - 1) * page_size,
    )
    .await
    {
        Ok((rows, total)) => {
            let items: Vec<ErrorReportDto> = rows
                .into_iter()
                .map(|row| ErrorReportDto {
                    id: row.id,
                    book_id: row.book_id,
                    chapter_id: row.chapter_id,
                    book_public_id: row.book_public_id,
                    chapter_public_id: row.chapter_public_id,
                    book_title: row.book_title,
                    chapter_title: row.chapter_title,
                    chapter_num: row.chapter_num,
                    reason: row.reason,
                    status: row.status,
                    user_id: row.user_id,
                    created_at: iso8601(&row.created_at),
                })
                .collect();
            HttpResponse::Ok().json(PaginatedDto::new(items, page, page_size, total))
        }
        Err(e) => {
            log::error!("list error reports failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[derive(Debug, Deserialize)]
struct UpdateStatusRequest {
    status: String,
}

#[patch("/error-reports/{id}")]
async fn update_error_report_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateStatusRequest>,
) -> HttpResponse {
    let status = body.status.trim();
    if !VALID_STATUS.contains(&status) {
        return ApiError::bad_request("status must be one of: pending, resolved").error_response();
    }
    let id = path.into_inner();
    let existing = match get_error_report(&state.db, id).await {
        Ok(Some(row)) => row,
        Ok(None) => return ApiError::not_found("error report not found").error_response(),
        Err(e) => {
            log::error!("get error report failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    if existing.status == status {
        return HttpResponse::Ok().json(serde_json::json!({ "ok": true, "id": id }));
    }

    match update_error_report_status(&state.db, id, status).await {
        Ok(true) => {
            // 只有「確認處理」（resolved）才通知會員；改回待處理與刪除皆不發訊息
            if status == "resolved" {
                if let Some(user_id) = existing.user_id {
                    let chapter_part = if existing.chapter_title.is_empty() {
                        String::new()
                    } else {
                        format!("「{}」", existing.chapter_title)
                    };
                    let title = "錯誤回報已處理";
                    let content = format!(
                        "您回報的《{}》{}問題已處理，感謝您的回報。",
                        existing.book_title, chapter_part
                    );
                    if let Err(e) = create_messages(
                        &state.db,
                        &[Some(user_id)],
                        "notice",
                        title,
                        &content,
                    )
                    .await
                    {
                        log::warn!("notify error report owner failed: {}", e);
                    }
                }
            }
            HttpResponse::Ok().json(serde_json::json!({ "ok": true, "id": id }))
        }
        Ok(false) => ApiError::not_found("error report not found").error_response(),
        Err(e) => {
            log::error!("update error report failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[delete("/error-reports/{id}")]
async fn delete_error_report_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();
    match delete_error_report(&state.db, id).await {
        Ok(true) => HttpResponse::Ok().json(serde_json::json!({ "ok": true, "id": id })),
        Ok(false) => ApiError::not_found("error report not found").error_response(),
        Err(e) => {
            log::error!("delete error report failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_error_reports_handler)
        .service(update_error_report_handler)
        .service(delete_error_report_handler);
}
