//! 後台推薦投稿管理 API
//!
//! - `GET /api/recommendations` — 列表（可依狀態篩選）
//! - `PATCH /api/recommendations/{id}` — 更新審核狀態
//! - `DELETE /api/recommendations/{id}` — 刪除投稿

use actix_web::error::ResponseError;
use actix_web::{delete, get, patch, web, HttpResponse};
use serde::{Deserialize, Serialize};

use crate::db::reader_repository::{get_recommendation, list_recommendations};
use crate::db::repository::{
    create_messages, delete_recommendation, update_recommendation_status,
};
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::{iso8601, PaginatedDto};
use crate::AppState;

const VALID_STATUS: &[&str] = &["pending", "approved", "rejected"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    status: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RecommendationDto {
    id: i32,
    user_id: Option<i32>,
    title: String,
    author: String,
    description: Option<String>,
    source_url: Option<String>,
    status: String,
    created_at: String,
}

#[get("/recommendations")]
async fn list_recommendations_handler(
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

    match list_recommendations(&state.db, status, page_size, (page - 1) * page_size).await {
        Ok((rows, total)) => {
            let items: Vec<RecommendationDto> = rows
                .into_iter()
                .map(|row| RecommendationDto {
                    id: row.id,
                    user_id: row.user_id,
                    title: row.title,
                    author: row.author,
                    description: row.description,
                    source_url: row.source_url,
                    status: row.status,
                    created_at: iso8601(&row.created_at),
                })
                .collect();
            HttpResponse::Ok().json(PaginatedDto::new(items, page, page_size, total))
        }
        Err(e) => {
            log::error!("list recommendations failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[derive(Debug, Deserialize)]
struct UpdateStatusRequest {
    status: String,
}

#[patch("/recommendations/{id}")]
async fn update_recommendation_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateStatusRequest>,
) -> HttpResponse {
    let status = body.status.trim();
    if !VALID_STATUS.contains(&status) {
        return ApiError::bad_request("status must be one of: pending, approved, rejected")
            .error_response();
    }
    let id = path.into_inner();
    let existing = match get_recommendation(&state.db, id).await {
        Ok(Some(row)) => row,
        Ok(None) => return ApiError::not_found("recommendation not found").error_response(),
        Err(e) => {
            log::error!("get recommendation failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    if existing.status == status {
        return HttpResponse::Ok().json(serde_json::json!({ "ok": true, "id": id }));
    }

    match update_recommendation_status(&state.db, id, status).await {
        Ok(true) => {
            // 通過／拒絕時自動通知投稿會員；訪客投稿（user_id 為空）不處理
            if status == "approved" || status == "rejected" {
                if let Some(user_id) = existing.user_id {
                    let (title, content) = if status == "approved" {
                        (
                            "推薦投稿已通過",
                            format!("您推薦的《{}》已通過審核，感謝您的分享！", existing.title),
                        )
                    } else {
                        (
                            "推薦投稿未通過",
                            format!("您推薦的《{}》未通過審核。", existing.title),
                        )
                    };
                    if let Err(e) = create_messages(
                        &state.db,
                        &[Some(user_id)],
                        "notice",
                        &title,
                        &content,
                    )
                    .await
                    {
                        log::warn!("notify recommendation owner failed: {}", e);
                    }
                }
            }
            HttpResponse::Ok().json(serde_json::json!({ "ok": true, "id": id }))
        }
        Ok(false) => ApiError::not_found("recommendation not found").error_response(),
        Err(e) => {
            log::error!("update recommendation failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[delete("/recommendations/{id}")]
async fn delete_recommendation_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();
    match delete_recommendation(&state.db, id).await {
        Ok(true) => HttpResponse::Ok().json(serde_json::json!({ "ok": true, "id": id })),
        Ok(false) => ApiError::not_found("recommendation not found").error_response(),
        Err(e) => {
            log::error!("delete recommendation failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_recommendations_handler)
        .service(update_recommendation_handler)
        .service(delete_recommendation_handler);
}
