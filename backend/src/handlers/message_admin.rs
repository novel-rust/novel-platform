//! 後台訊息管理 API
//!
//! - `GET /api/messages` — 訊息列表（群發 + 指定會員）
//! - `POST /api/messages` — 發送群發或指定會員訊息
//! - `DELETE /api/messages/{id}` — 刪除訊息（群發會一併清除會員狀態）

use actix_web::error::ResponseError;
use actix_web::{delete, get, post, web, HttpResponse};
use serde::{Deserialize, Serialize};

use crate::db::repository::{create_messages, delete_message_admin, list_messages_admin};
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::{iso8601, PaginatedDto};
use crate::AppState;

const VALID_TYPES: &[&str] = &["system", "reply", "notice"];

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListQuery {
    page: Option<i32>,
    page_size: Option<i32>,
    keyword: Option<String>,
    #[serde(rename = "type")]
    msg_type: Option<String>,
    /// `1` / `true` = 只看群發；`0` / `false` = 只看指定會員
    broadcast: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AdminMessageDto {
    id: i32,
    is_broadcast: bool,
    user_id: Option<i32>,
    username: Option<String>,
    #[serde(rename = "type")]
    msg_type: String,
    title: String,
    content: String,
    is_read: bool,
    created_at: String,
}

#[get("/messages")]
async fn list_messages_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    query: web::Query<ListQuery>,
) -> HttpResponse {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 100);
    let keyword = query.keyword.as_deref().unwrap_or("").trim();
    let msg_type = query
        .msg_type
        .as_deref()
        .map(str::trim)
        .filter(|s| VALID_TYPES.contains(s));
    let broadcast = match query.broadcast.as_deref().map(str::trim) {
        Some("1") | Some("true") => Some(true),
        Some("0") | Some("false") => Some(false),
        _ => None,
    };

    match list_messages_admin(
        &state.db,
        keyword,
        msg_type,
        broadcast,
        page_size,
        (page - 1) * page_size,
    )
    .await
    {
        Ok((rows, total)) => {
            let items: Vec<AdminMessageDto> = rows
                .into_iter()
                .map(|row| AdminMessageDto {
                    id: row.id,
                    is_broadcast: row.user_id.is_none(),
                    user_id: row.user_id,
                    username: row.username,
                    msg_type: row.msg_type,
                    title: row.title,
                    content: row.content,
                    is_read: row.is_read,
                    created_at: iso8601(&row.created_at),
                })
                .collect();
            HttpResponse::Ok().json(PaginatedDto::new(items, page, page_size, total))
        }
        Err(e) => {
            log::error!("list admin messages failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateMessageRequest {
    /// true = 全體會員群發；false = 依 `user_ids` 指定會員
    #[serde(default)]
    broadcast: bool,
    #[serde(default)]
    user_ids: Vec<i32>,
    #[serde(rename = "type")]
    msg_type: Option<String>,
    title: String,
    content: String,
}

#[post("/messages")]
async fn create_message_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<CreateMessageRequest>,
) -> HttpResponse {
    let title = body.title.trim();
    let content = body.content.trim();
    if title.is_empty() {
        return ApiError::bad_request("title is required").error_response();
    }
    if content.is_empty() {
        return ApiError::bad_request("content is required").error_response();
    }
    let msg_type = body.msg_type.as_deref().unwrap_or("system");
    if !VALID_TYPES.contains(&msg_type) {
        return ApiError::bad_request("type must be one of: system, reply, notice")
            .error_response();
    }

    let recipients: Vec<Option<i32>> = if body.broadcast {
        vec![None]
    } else {
        let mut ids = body.user_ids.clone();
        ids.sort_unstable();
        ids.dedup();
        if ids.is_empty() {
            return ApiError::bad_request("userIds must not be empty for targeted messages")
                .error_response();
        }
        for id in &ids {
            match sqlx::query_scalar::<_, i32>("SELECT id FROM users WHERE id = ?1")
                .bind(id)
                .fetch_optional(&state.db)
                .await
            {
                Ok(Some(_)) => {}
                Ok(None) => {
                    return ApiError::bad_request(format!("user not found: {id}"))
                        .error_response();
                }
                Err(e) => {
                    log::error!("validate message recipient failed: {}", e);
                    return ApiError::from(e).error_response();
                }
            }
        }
        ids.into_iter().map(Some).collect()
    };

    match create_messages(&state.db, &recipients, msg_type, title, content).await {
        Ok(created) => HttpResponse::Created().json(serde_json::json!({
            "created": created,
            "broadcast": body.broadcast,
        })),
        Err(e) => {
            log::error!("create messages failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[delete("/messages/{id}")]
async fn delete_message_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();
    match delete_message_admin(&state.db, id).await {
        Ok(true) => HttpResponse::Ok().json(serde_json::json!({
            "deleted": true,
            "id": id,
        })),
        Ok(false) => ApiError::not_found("message not found").error_response(),
        Err(e) => {
            log::error!("delete message failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_messages_handler)
        .service(create_message_handler)
        .service(delete_message_handler);
}
