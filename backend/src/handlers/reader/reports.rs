//! 讀者端錯誤回報 API
//!
//! `POST /api/reader/error-reports` — 回報章節內容錯誤（公開，不需登入）

use actix_web::error::ResponseError;
use actix_web::http::header::AUTHORIZATION;
use actix_web::{post, web, HttpRequest, HttpResponse};
use serde::Deserialize;

use crate::db::repository::{
    count_guest_error_reports_today, count_member_error_reports_today, create_error_report,
    get_chapter_by_num, get_chapter_by_public_id, resolve_book_by_ident,
};
use crate::handlers::auth_guard::{verify_authorization_header, ROLE_MEMBER};
use crate::handlers::error::ApiError;
use crate::AppState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateReportRequest {
    /// 書籍 public_id（相容舊內部 id；接受數字或字串）
    #[serde(deserialize_with = "deserialize_i64_flexible")]
    book_id: i64,
    /// 章節 public_id（可省略；接受數字或字串）
    #[serde(default, deserialize_with = "deserialize_opt_i64_flexible")]
    chapter_id: Option<i64>,
    reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum IdValue {
    Int(i64),
    Str(String),
}

fn id_value_to_i64(value: IdValue) -> Result<i64, String> {
    match value {
        IdValue::Int(value) => Ok(value),
        IdValue::Str(value) => value
            .trim()
            .parse::<i64>()
            .map_err(|_| format!("invalid id: {value}")),
    }
}

fn deserialize_i64_flexible<'de, D>(deserializer: D) -> Result<i64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = IdValue::deserialize(deserializer)?;
    id_value_to_i64(value).map_err(serde::de::Error::custom)
}

fn deserialize_opt_i64_flexible<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<IdValue>::deserialize(deserializer)?;
    match value {
        None => Ok(None),
        Some(value) => id_value_to_i64(value)
            .map(Some)
            .map_err(serde::de::Error::custom),
    }
}

#[post("/error-reports")]
async fn create_error_report_handler(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<CreateReportRequest>,
) -> HttpResponse {
    let reason = body.reason.trim();
    if reason.is_empty() {
        return ApiError::bad_request("reason is required").error_response();
    }
    if reason.chars().count() > 2000 {
        return ApiError::bad_request("reason must be at most 2000 characters").error_response();
    }

    // 每日上限：會員 5 條、訪客（同 IP）1 條
    let member_id = optional_member_id(&req);
    let ip = req
        .connection_info()
        .realip_remote_addr()
        .map(str::to_string)
        .or_else(|| req.peer_addr().map(|addr| addr.ip().to_string()))
        .unwrap_or_else(|| "unknown".to_string());

    match member_id {
        Some(user_id) => match count_member_error_reports_today(&state.db, user_id).await {
            Ok(count) if count >= 5 => {
                return ApiError::too_many_requests("每位會員每日最多回報 5 次").error_response();
            }
            Ok(_) => {}
            Err(e) => {
                log::error!("count member error reports failed: {}", e);
                return ApiError::from(e).error_response();
            }
        },
        None => match count_guest_error_reports_today(&state.db, &ip).await {
            Ok(count) if count >= 1 => {
                return ApiError::too_many_requests("訪客每日最多回報 1 次，請登入後再回報")
                    .error_response();
            }
            Ok(_) => {}
            Err(e) => {
                log::error!("count guest error reports failed: {}", e);
                return ApiError::from(e).error_response();
            }
        },
    }

    let book = match resolve_book_by_ident(&state.db, body.book_id).await {
        Ok(Some(book)) => book,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("resolve error report book failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let chapter = match body.chapter_id {
        Some(chapter_ident) => {
            let by_public =
                match get_chapter_by_public_id(&state.db, body.book_id, chapter_ident).await {
                    Ok(chapter) => chapter,
                    Err(e) => {
                        log::error!("resolve error report chapter failed: {}", e);
                        return ApiError::from(e).error_response();
                    }
                };
            let chapter = match by_public {
                Some(chapter) => Some(chapter),
                None if chapter_ident <= i32::MAX as i64 => {
                    match get_chapter_by_num(&state.db, book.id, chapter_ident as i32).await {
                        Ok(chapter) => chapter,
                        Err(e) => {
                            log::error!("resolve error report chapter num failed: {}", e);
                            return ApiError::from(e).error_response();
                        }
                    }
                }
                None => None,
            };
            match chapter {
                Some(chapter) => Some(chapter),
                None => return ApiError::not_found("chapter not found").error_response(),
            }
        }
        None => None,
    };

    match create_error_report(
        &state.db,
        book.id,
        chapter.as_ref().map(|c| c.id),
        book.public_id,
        chapter.as_ref().and_then(|c| c.public_id),
        &book.title,
        chapter
            .as_ref()
            .map(|c| c.chapter_title.as_str())
            .unwrap_or(""),
        chapter.as_ref().map(|c| c.chapter_num),
        reason,
        member_id,
        Some(&ip),
    )
    .await
    {
        Ok(id) => HttpResponse::Created().json(serde_json::json!({
            "ok": true,
            "id": id,
        })),
        Err(e) => {
            log::error!("create error report failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

/// 若請求帶有有效的會員 JWT，回傳會員 ID；訪客或其他角色回傳 `None`。
fn optional_member_id(req: &HttpRequest) -> Option<i32> {
    let header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())?;
    let claims = verify_authorization_header(Some(header)).ok()?;
    if claims.role.as_deref() != Some(ROLE_MEMBER) {
        return None;
    }
    i32::try_from(claims.sub).ok()
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(create_error_report_handler);
}
