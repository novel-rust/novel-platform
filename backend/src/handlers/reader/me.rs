//! 前台會員資料 API
//!
//! - `GET /api/reader/me` — 個人資料
//! - `PATCH /api/reader/me` — 修改暱稱／Email／頭像
//! - `PUT /api/reader/me/password` — 修改密碼
//! - `GET /api/reader/me/bookshelf` — 書架列表
//! - `POST /api/reader/me/bookshelf/{bookId}` — 加入書架
//! - `DELETE /api/reader/me/bookshelf/{bookId}` — 移出書架
//! - `GET /api/reader/me/history` — 閱讀歷史
//! - `PUT /api/reader/me/history/{bookId}` — 更新閱讀進度
//! - `DELETE /api/reader/me/history/{bookId}` — 移除歷史
//! - `GET /api/reader/me/messages` — 訊息列表
//! - `PATCH /api/reader/me/messages/{messageId}` — 標記已讀
//! - `DELETE /api/reader/me/messages/{messageId}` — 刪除訊息
//! - `POST /api/reader/recommendations` — 推薦好書投稿
//!
//! 契約見 `docs/READER_MIGRATION_PLAN.md` §7.2。

use actix_web::error::ResponseError;
use actix_web::{delete, get, patch, post, put, web, HttpResponse};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use serde::Deserialize;

use crate::db::reader_repository::{
    create_recommendation, delete_message, delete_reading_history, list_member_bookshelf,
    list_messages, list_reading_history, mark_message_read, update_member_profile,
    MemberProfileUpdate, MemberRow,
};
use crate::db::repository::{add_to_bookshelf, book_shelf_entry_exists, remove_from_bookshelf};
use crate::db::repository::count_recommendations_today;
use crate::handlers::auth_guard::MemberUser;
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::{iso8601, BookSummaryDto, PaginatedDto};
use crate::AppState;

// ---------------------------------------------------------------------------
// 請求體
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProfileRequest {
    nickname: Option<String>,
    email: Option<String>,
    avatar_url: Option<String>,
    show_adult_covers: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UpdatePasswordRequest {
    current_password: String,
    new_password: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageQuery {
    page: Option<i32>,
    page_size: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReadProgressRequest {
    chapter_num: i32,
    progress: Option<i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct MarkReadRequest {
    #[serde(default)]
    is_read: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecommendationRequest {
    title: String,
    author: String,
    description: Option<String>,
    source_url: Option<String>,
}

fn page_params(query: &PageQuery) -> (i32, i32) {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 60);
    (page, page_size)
}

// ---------------------------------------------------------------------------
// 個人資料
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MemberProfileDto {
    id: i32,
    username: String,
    nickname: Option<String>,
    email: Option<String>,
    avatar_url: Option<String>,
    created_at: String,
    show_adult_covers: bool,
}

impl From<MemberRow> for MemberProfileDto {
    fn from(row: MemberRow) -> Self {
        Self {
            id: row.id,
            username: row.username,
            nickname: row.nickname,
            email: row.email,
            avatar_url: row.avatar_url,
            created_at: iso8601(&row.created_at),
            show_adult_covers: row.show_adult_covers,
        }
    }
}

#[get("/me")]
async fn get_me(member: MemberUser, state: web::Data<AppState>) -> HttpResponse {
    match crate::db::reader_repository::get_member_by_id(&state.db, member.user_id).await {
        Ok(Some(row)) => HttpResponse::Ok().json(MemberProfileDto::from(row)),
        Ok(None) => ApiError::unauthorized("user not found").error_response(),
        Err(e) => {
            log::error!("get member failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[patch("/me")]
async fn update_me(
    member: MemberUser,
    state: web::Data<AppState>,
    body: web::Json<UpdateProfileRequest>,
) -> HttpResponse {
    if let Some(email) = body.email.as_deref() {
        let email = email.trim();
        if !email.is_empty() && !email.contains('@') {
            return ApiError::bad_request("email is invalid").error_response();
        }
    }

    let update = MemberProfileUpdate {
        nickname: body.nickname.as_ref().map(|s| s.trim().to_string()),
        email: body.email.as_ref().map(|s| s.trim().to_string()),
        avatar_url: body.avatar_url.as_ref().map(|s| s.trim().to_string()),
        show_adult_covers: body.show_adult_covers,
    };

    match update_member_profile(&state.db, member.user_id, &update).await {
        Ok(row) => HttpResponse::Ok().json(MemberProfileDto::from(row)),
        Err(e) => {
            log::error!("update member profile failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

fn verify_password(password: &str, stored: &str) -> bool {
    match PasswordHash::new(stored) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

#[put("/me/password")]
async fn update_password(
    member: MemberUser,
    state: web::Data<AppState>,
    body: web::Json<UpdatePasswordRequest>,
) -> HttpResponse {
    let member_row =
        match crate::db::reader_repository::get_member_by_id(&state.db, member.user_id).await {
            Ok(Some(row)) => row,
            Ok(None) => return ApiError::unauthorized("user not found").error_response(),
            Err(e) => {
                log::error!("get member for password change failed: {}", e);
                return ApiError::from(e).error_response();
            }
        };

    if !verify_password(&body.current_password, &member_row.password_hash) {
        return ApiError::unauthorized("current password is incorrect").error_response();
    }
    if body.new_password.len() < 6 {
        return ApiError::bad_request("new password must be at least 6 characters")
            .error_response();
    }
    if !crate::handlers::password::is_strong_password(&body.new_password) {
        return ApiError::bad_request(crate::handlers::password::PASSWORD_RULE_MESSAGE)
            .error_response();
    }

    let salt = SaltString::generate(&mut rand::rngs::OsRng);
    let new_hash = match Argon2::default()
        .hash_password(body.new_password.as_bytes(), &salt)
        .map(|h| h.to_string())
    {
        Ok(h) => h,
        Err(e) => {
            log::error!("hash new password failed: {}", e);
            return ApiError::internal_error("server error").error_response();
        }
    };

    match crate::db::repository::reset_user_password(&state.db, member.user_id, &new_hash).await {
        Ok(_) => HttpResponse::Ok().json(serde_json::json!({ "ok": true })),
        Err(e) => {
            log::error!("reset password failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// 書架
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct LastReadDto {
    chapter_num: i32,
    chapter_title: String,
    progress: i32,
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct BookshelfItemDto {
    #[serde(flatten)]
    book: BookSummaryDto,
    added_at: String,
    last_read: Option<LastReadDto>,
}

#[get("/me/bookshelf")]
async fn get_bookshelf(
    member: MemberUser,
    state: web::Data<AppState>,
    query: web::Query<PageQuery>,
) -> HttpResponse {
    let (page, page_size) = page_params(&query);

    match list_member_bookshelf(&state.db, member.user_id, page_size, (page - 1) * page_size).await
    {
        Ok((rows, total)) => {
            let items: Vec<BookshelfItemDto> = rows
                .into_iter()
                .map(|row| {
                    let last_read = match (
                        row.last_chapter_num,
                        row.last_chapter_title.clone(),
                        row.last_progress,
                    ) {
                        (Some(num), Some(title), Some(progress)) => Some(LastReadDto {
                            chapter_num: num,
                            chapter_title: title,
                            progress,
                        }),
                        _ => None,
                    };
                    BookshelfItemDto {
                        book: BookSummaryDto::from_row(row.book),
                        added_at: iso8601(&row.added_at),
                        last_read,
                    }
                })
                .collect();

            HttpResponse::Ok().json(PaginatedDto::new(items, page, page_size, total))
        }
        Err(e) => {
            log::error!("list bookshelf failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

/// 依 public_id 載入可見書籍的內部 id。
async fn load_book_id(state: &AppState, public_id: i64) -> Result<i32, HttpResponse> {
    match crate::db::reader_repository::get_public_book_by_public_id(&state.db, public_id).await {
        Ok(Some(book)) => Ok(book.id),
        Ok(None) => Err(ApiError::not_found("book not found").error_response()),
        Err(e) => {
            log::error!("get public book failed: {}", e);
            Err(ApiError::from(e).error_response())
        }
    }
}

#[post("/me/bookshelf/{book_id}")]
async fn add_bookshelf(
    member: MemberUser,
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let book_id = match load_book_id(&state, path.into_inner()).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };

    match add_to_bookshelf(&state.db, member.user_id, book_id).await {
        Ok((_shelf, inserted)) => {
            // 書架首次加入才累加收藏增量（重複加入冪等，不重複計數）
            if inserted {
                state.stats.record_fav(book_id, 1);
            }
            // 書架屬於推薦畫像的一部分，立即讓「猜你喜歡」失效
            state
                .cache
                .remove_for_you(&crate::cache::for_you_key(member.user_id))
                .await;
            HttpResponse::Created().json(serde_json::json!({ "ok": true, "inserted": inserted }))
        }
        Err(e) => {
            log::error!("add to bookshelf failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[delete("/me/bookshelf/{book_id}")]
async fn remove_bookshelf(
    member: MemberUser,
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let book_id = match load_book_id(&state, path.into_inner()).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };

    match remove_from_bookshelf(&state.db, member.user_id, book_id).await {
        Ok(removed) => {
            if removed {
                state.stats.record_fav(book_id, -1);
            }
            state
                .cache
                .remove_for_you(&crate::cache::for_you_key(member.user_id))
                .await;
            HttpResponse::Ok().json(serde_json::json!({ "ok": true, "removed": removed }))
        }
        Err(e) => {
            log::error!("remove from bookshelf failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// 閱讀歷史
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryItemDto {
    #[serde(flatten)]
    book: BookSummaryDto,
    chapter_num: i32,
    chapter_title: String,
    progress: i32,
    last_read_at: String,
}

#[get("/me/history")]
async fn get_history(
    member: MemberUser,
    state: web::Data<AppState>,
    query: web::Query<PageQuery>,
) -> HttpResponse {
    let (page, page_size) = page_params(&query);

    match list_reading_history(&state.db, member.user_id, page_size, (page - 1) * page_size).await {
        Ok((rows, total)) => {
            let items: Vec<HistoryItemDto> = rows
                .into_iter()
                .map(|row| HistoryItemDto {
                    book: BookSummaryDto::from_row(row.book),
                    chapter_num: row.chapter_num,
                    chapter_title: row.chapter_title,
                    progress: row.progress,
                    last_read_at: iso8601(&row.last_read_at),
                })
                .collect();

            HttpResponse::Ok().json(PaginatedDto::new(items, page, page_size, total))
        }
        Err(e) => {
            log::error!("list reading history failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[put("/me/history/{book_id}")]
async fn update_history(
    member: MemberUser,
    state: web::Data<AppState>,
    path: web::Path<i64>,
    body: web::Json<ReadProgressRequest>,
) -> HttpResponse {
    let book_id = match load_book_id(&state, path.into_inner()).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };

    if body.chapter_num < 1 {
        return ApiError::bad_request("chapterNum must be >= 1").error_response();
    }

    // 先寫入記憶體緩衝，由背景刷盤協程（與書籍統計共用 120 秒週期）批量落盤。
    state.stats.record_reading_progress(
        member.user_id,
        book_id,
        body.chapter_num,
        body.progress.unwrap_or(0),
    );
    HttpResponse::Ok().json(serde_json::json!({ "ok": true, "pending": true }))
}

#[delete("/me/history/{book_id}")]
async fn delete_history(
    member: MemberUser,
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let book_id = match load_book_id(&state, path.into_inner()).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };

    match delete_reading_history(&state.db, member.user_id, book_id).await {
        Ok(_) => HttpResponse::Ok().json(serde_json::json!({ "ok": true })),
        Err(e) => {
            log::error!("delete reading history failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// 訊息
// ---------------------------------------------------------------------------

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MessageDto {
    id: i32,
    #[serde(rename = "type")]
    msg_type: String,
    type_label: String,
    type_color: String,
    title: String,
    content: String,
    is_read: bool,
    created_at: String,
    /// true = 群發系統訊息（使用者刪除只解除自己的關聯）
    is_broadcast: bool,
}

fn message_style(msg_type: &str) -> (&'static str, &'static str) {
    match msg_type {
        "system" => ("系統訊息", "#64748b"),
        "reply" => ("回覆通知", "#2563eb"),
        "notice" => ("公告提醒", "#d97706"),
        _ => ("訊息", "#64748b"),
    }
}

#[get("/me/messages")]
async fn get_messages(
    member: MemberUser,
    state: web::Data<AppState>,
    query: web::Query<PageQuery>,
) -> HttpResponse {
    let (page, page_size) = page_params(&query);

    match list_messages(&state.db, member.user_id, page_size, (page - 1) * page_size).await {
        Ok((rows, total)) => {
            let items: Vec<MessageDto> = rows
                .into_iter()
                .map(|row| {
                    let (label, color) = message_style(&row.msg_type);
                    MessageDto {
                        id: row.id,
                        msg_type: row.msg_type,
                        type_label: label.to_string(),
                        type_color: color.to_string(),
                        title: row.title,
                        content: row.content,
                        is_read: row.is_read,
                        created_at: iso8601(&row.created_at),
                        is_broadcast: row.is_broadcast,
                    }
                })
                .collect();

            HttpResponse::Ok().json(PaginatedDto::new(items, page, page_size, total))
        }
        Err(e) => {
            log::error!("list messages failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[patch("/me/messages/{message_id}")]
async fn patch_message(
    member: MemberUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: Option<web::Json<MarkReadRequest>>,
) -> HttpResponse {
    let mark_read = body.as_ref().and_then(|b| b.is_read).unwrap_or(true);
    let message_id = path.into_inner();

    if !mark_read {
        // 目前僅支援標記已讀；其他狀態維持不變。
        return HttpResponse::Ok().json(serde_json::json!({ "ok": true }));
    }

    match mark_message_read(&state.db, member.user_id, message_id).await {
        Ok(true) => HttpResponse::Ok().json(serde_json::json!({ "ok": true })),
        Ok(false) => ApiError::not_found("message not found").error_response(),
        Err(e) => {
            log::error!("mark message read failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[delete("/me/messages/{message_id}")]
async fn delete_message_handler(
    member: MemberUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    match delete_message(&state.db, member.user_id, path.into_inner()).await {
        Ok(true) => HttpResponse::Ok().json(serde_json::json!({ "ok": true })),
        Ok(false) => ApiError::not_found("message not found").error_response(),
        Err(e) => {
            log::error!("delete message failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// 推薦投稿（需登入）
// ---------------------------------------------------------------------------

#[post("/recommendations")]
async fn create_recommendation_handler(
    state: web::Data<AppState>,
    member: MemberUser,
    body: web::Json<RecommendationRequest>,
) -> HttpResponse {
    let title = body.title.trim();
    let author = body.author.trim();
    if title.is_empty() || author.is_empty() {
        return ApiError::bad_request("title and author are required").error_response();
    }

    match count_recommendations_today(&state.db, member.user_id).await {
        Ok(count) if count >= 5 => {
            return ApiError::too_many_requests("每位會員每日最多推薦 5 次").error_response();
        }
        Ok(_) => {}
        Err(e) => {
            log::error!("count recommendations failed: {}", e);
            return ApiError::from(e).error_response();
        }
    }

    match create_recommendation(
        &state.db,
        Some(member.user_id),
        title,
        author,
        body.description.as_deref().map(str::trim),
        body.source_url.as_deref().map(str::trim),
    )
    .await
    {
        Ok(_) => HttpResponse::Created().json(serde_json::json!({ "ok": true })),
        Err(e) => {
            log::error!("create recommendation failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(get_me)
        .service(update_me)
        .service(update_password)
        .service(get_bookshelf)
        .service(add_bookshelf)
        .service(remove_bookshelf)
        .service(get_history)
        .service(update_history)
        .service(delete_history)
        .service(get_messages)
        .service(patch_message)
        .service(delete_message_handler)
        .service(create_recommendation_handler);
}
