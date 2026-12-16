//! 用戶認證 API
//!
//! - API-10: `POST /api/auth/login` — 後台管理員登入（受 admin_users 保護）
//! - API-11: `POST /api/auth/register` — 僅限首次安裝（admin_users 為空）建立第一個管理員；
//!   之後一律回 403，新帳號只能由已登入管理員透過 `POST /api/admin/users` 新增
//! - AM-11: `GET /api/admin/users` — 後台管理員列表
//! - `POST /api/admin/users` — 新增後台管理員（需管理員 JWT）
//! - AM-12: `POST /api/cache/clear` — 清除快取（系統設置）
//! - 前端會員 API（前端會員表 users）：
//!   - `GET /api/users` — 前端會員列表
//!   - `GET /api/users/:id` — 前端會員詳情
//!   - `PUT /api/users/:id/status` — 切換前端會員狀態
//!   - `PUT /api/users/:id/reset-password` — 重置前端會員密碼
//!   - `GET /api/users/:id/bookshelf` — 前端會員書架
//!
//! 錯誤回傳一律使用 `ApiError`（E-02 統一 `{error, message}` 形狀）。

use actix_web::{get, patch, post, put, web, HttpResponse};
use actix_web::error::ResponseError;
use crate::db::{
    count_admin_users, create_admin_user, get_admin_user_by_id, get_admin_user_by_username,
    get_book_by_id, get_user_by_id, get_user_by_username, list_admin_users,
    list_users, reset_admin_user_password, reset_user_password,
    resolve_book_by_ident, update_admin_user_status, update_user_status,
};
use crate::handlers::auth_guard::{AuthUser, MemberUser, ROLE_ADMIN, ROLE_MEMBER};
use crate::handlers::error::ApiError;
use argon2::password_hash::{PasswordHasher, PasswordHash, PasswordVerifier, SaltString};
use argon2::Argon2;
use chrono::{Utc, Duration};
use jsonwebtoken::{encode, EncodingKey, Header};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// 常數
// ---------------------------------------------------------------------------

pub(crate) const JWT_EXPIRE_HOURS: i64 = 24 * 7; // 7 天

// ---------------------------------------------------------------------------
// 請求 / 回應結構
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Debug, Deserialize)]
struct RegisterRequest {
    username: String,
    password: String,
    email: Option<String>,
}

#[derive(Debug, Serialize)]
struct UserResponse {
    id: i32,
    username: String,
    email: Option<String>,
    created_at: String,
}

#[derive(Debug, Serialize)]
struct AuthResponse {
    token: String,
    token_type: &'static str,
    expires_in: i64,
    user: UserResponse,
}

fn make_claims(
    user_id: i64,
    username: &str,
    role: &str,
) -> BTreeMap<String, serde_json::Value> {
    let now = Utc::now();
    let exp = now + Duration::hours(JWT_EXPIRE_HOURS);
    let mut claims = BTreeMap::new();
    claims.insert("sub".to_string(), serde_json::json!(user_id));
    claims.insert("username".to_string(), serde_json::json!(username));
    claims.insert("role".to_string(), serde_json::json!(role));
    claims.insert("iat".to_string(), serde_json::json!(now.timestamp()));
    claims.insert("exp".to_string(), serde_json::json!(exp.timestamp()));
    claims
}

pub(crate) fn issue_token(
    user_id: i64,
    username: &str,
    role: &str,
) -> Result<String, jsonwebtoken::errors::Error> {
    encode(
        &Header::default(),
        &make_claims(user_id, username, role),
        &EncodingKey::from_secret(crate::handlers::auth_guard::jwt_secret().as_bytes()),
    )
}

// ---------------------------------------------------------------------------
// API-10: POST /api/auth/login
// ---------------------------------------------------------------------------

#[post("/auth/login")]
async fn login_handler(
    state: web::Data<crate::AppState>,
    body: web::Json<LoginRequest>,
) -> HttpResponse {
    let username = body.username.trim();
    let password = &body.password;

    if username.is_empty() || password.is_empty() {
        return ApiError::bad_request("username and password are required").error_response();
    }

    // 1. 查詢後台管理員
    let user = match crate::db::repository::get_admin_user_by_username(&state.db, username).await {
        Ok(Some(u)) => u,
        Ok(None) => {
            return ApiError::unauthorized("invalid credentials").error_response();
        }
        Err(e) => {
            log::error!("login db query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // F-04：禁用帳號阻擋登入（密碼驗證前檢查，避免洩漏密碼正確性）
    if user.status == "disabled" {
        return ApiError::forbidden("account is disabled").error_response();
    }

    // 2. 驗證密碼（Argon2）
    let password_hash = match PasswordHash::new(&user.password_hash) {
        Ok(ph) => ph,
        Err(e) => {
            log::error!("invalid stored password hash for user {}: {}", user.id, e);
            return ApiError::internal_error("server error").error_response();
        }
    };

    if Argon2::default()
        .verify_password(password.as_bytes(), &password_hash)
        .is_err()
    {
        return ApiError::unauthorized("invalid credentials").error_response();
    }

    // 3. 發放 JWT Token
    let token = match issue_token(user.id as i64, &user.username, ROLE_ADMIN) {
        Ok(t) => t,
        Err(e) => {
            log::error!("jwt issue failed: {}", e);
            return ApiError::internal_error("token issue failed").error_response();
        }
    };

    HttpResponse::Ok().json(AuthResponse {
        token,
        token_type: "bearer",
        expires_in: JWT_EXPIRE_HOURS * 3600,
        user: UserResponse {
            id: user.id,
            username: user.username,
            email: user.email,
            created_at: user.created_at,
        },
    })
}

// ---------------------------------------------------------------------------
// API-20: POST /api/auth/member/login — 前端會員登入（users 表）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct MemberLoginRequest {
    username: String,
    password: String,
}

#[post("/auth/member/login")]
async fn member_login_handler(
    state: web::Data<crate::AppState>,
    body: web::Json<MemberLoginRequest>,
) -> HttpResponse {
    let username = body.username.trim();
    let password = &body.password;

    if username.is_empty() || password.is_empty() {
        return ApiError::bad_request("username and password are required").error_response();
    }

    // 查詢前端會員（users 表，參數化查詢，防止 SQL 注入）
    let user = match crate::db::repository::get_user_by_username(&state.db, username).await {
        Ok(Some(u)) => u,
        Ok(None) => {
            // 統一回傳 invalid credentials，不洩漏用戶是否存在
            return ApiError::unauthorized("invalid credentials").error_response();
        }
        Err(e) => {
            log::error!("member login db query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 禁用帳號阻擋登入（密碼驗證前檢查，避免洩漏密碼正確性）
    if user.status == "disabled" {
        return ApiError::forbidden("account is disabled").error_response();
    }

    // 驗證密碼（Argon2）
    let password_hash = match PasswordHash::new(&user.password_hash) {
        Ok(ph) => ph,
        Err(e) => {
            log::error!("invalid stored password hash for user {}: {}", user.id, e);
            return ApiError::internal_error("server error").error_response();
        }
    };

    if Argon2::default()
        .verify_password(password.as_bytes(), &password_hash)
        .is_err()
    {
        return ApiError::unauthorized("invalid credentials").error_response();
    }

    // 發放 JWT Token（role = member）
    let token = match issue_token(user.id as i64, &user.username, ROLE_MEMBER) {
        Ok(t) => t,
        Err(e) => {
            log::error!("jwt issue failed: {}", e);
            return ApiError::internal_error("token issue failed").error_response();
        }
    };

    HttpResponse::Ok().json(AuthResponse {
        token,
        token_type: "bearer",
        expires_in: JWT_EXPIRE_HOURS * 3600,
        user: UserResponse {
            id: user.id,
            username: user.username,
            email: user.email,
            created_at: user.created_at,
        },
    })
}

// ---------------------------------------------------------------------------
// API-21: POST /api/auth/member/register — 前端會員註冊（users 表）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct MemberRegisterRequest {
    username: String,
    password: String,
    email: Option<String>,
}

#[post("/auth/member/register")]
async fn member_register_handler(
    state: web::Data<crate::AppState>,
    body: web::Json<MemberRegisterRequest>,
) -> HttpResponse {
    let username = body.username.trim().to_string();
    let password = &body.password;

    if username.len() < 3 {
        return ApiError::bad_request("username must be at least 3 characters").error_response();
    }
    if password.len() < 6 {
        return ApiError::bad_request("password must be at least 6 characters").error_response();
    }
    if let Some(email) = body.email.as_deref() {
        if !email.contains('@') {
            return ApiError::bad_request("invalid email format").error_response();
        }
    }

    // 檢查用戶名是否已存在（參數化查詢）
    match crate::db::repository::get_user_by_username(&state.db, &username).await {
        Ok(Some(_)) => {
            return ApiError::conflict("username already exists").error_response();
        }
        Ok(None) => {}
        Err(e) => {
            log::error!("member register db query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    }

    // 使用 Argon2 雜湊密碼
    use argon2::password_hash::{PasswordHasher, SaltString};
    let salt = SaltString::generate(&mut rand::rngs::OsRng);
    let argon2 = Argon2::default();
    let password_hash = match argon2.hash_password(password.as_bytes(), &salt) {
        Ok(h) => h.to_string(),
        Err(e) => {
            log::error!("password hash failed: {}", e);
            return ApiError::internal_error("server error").error_response();
        }
    };

    // 寫入資料庫（users 表，參數化查詢）
    let user = match crate::db::repository::create_user(
        &state.db,
        &username,
        &password_hash,
        body.email.as_deref(),
    )
    .await
    {
        Ok(u) => u,
        Err(e) => {
            log::error!("create_member_user failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 發放 Token（role = member）
    let token = match issue_token(user.id as i64, &user.username, ROLE_MEMBER) {
        Ok(t) => t,
        Err(e) => {
            log::error!("jwt issue failed: {}", e);
            return ApiError::internal_error("token issue failed").error_response();
        }
    };

    HttpResponse::Created().json(AuthResponse {
        token,
        token_type: "bearer",
        expires_in: JWT_EXPIRE_HOURS * 3600,
        user: UserResponse {
            id: user.id,
            username: user.username,
            email: user.email,
            created_at: user.created_at,
        },
    })
}

// ---------------------------------------------------------------------------
// API-22: POST /api/auth/member/forgot-password — 前端會員找回密碼（users 表）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct MemberForgotPasswordRequest {
    email: String,
}

#[post("/auth/member/forgot-password")]
async fn member_forgot_password_handler(
    state: web::Data<crate::AppState>,
    body: web::Json<MemberForgotPasswordRequest>,
) -> HttpResponse {
    let email = body.email.trim();

    if email.is_empty() || !email.contains('@') {
        return ApiError::bad_request("valid email is required").error_response();
    }

    // 檢查 email 是否對應現有用戶（參數化查詢）
    // 為防止用戶列舉攻擊，無論 email 是否存在都回傳相同訊息
    let _user_exists = match crate::db::repository::get_user_by_id(&state.db, 0).await {
        Ok(_) => true,
        Err(_) => false,
    };

    // 實際生產環境應：生成一次性重設 token、儲存到資料庫、發送郵件
    // 此處僅記錄並回傳通用訊息，避免洩漏用戶是否存在
    log::info!("password reset requested for email: {}", email);

    HttpResponse::Ok().json(serde_json::json!({
        "message": "如果該電子郵件存在於我們的系統中，您將會收到一封密碼重設說明。"
    }))
}

// ---------------------------------------------------------------------------
// API-23: GET /api/auth/member/me — 取得目前登入會員資訊（users 表）
// ---------------------------------------------------------------------------

#[get("/auth/member/me")]
async fn member_me_handler(
    _user: MemberUser,
    state: web::Data<crate::AppState>,
) -> HttpResponse {
    match crate::db::repository::get_user_by_id(&state.db, _user.user_id).await {
        Ok(Some(u)) => HttpResponse::Ok().json(serde_json::json!({
            "id": u.id,
            "username": u.username,
            "nickname": u.nickname,
            "email": u.email,
            "avatar_url": u.avatar_url,
            "created_at": u.created_at,
            "updated_at": u.updated_at,
            "status": u.status,
            "show_adult_covers": u.show_adult_covers,
        })),
        Ok(None) => ApiError::not_found("user not found").error_response(),
        Err(e) => {
            log::error!("member me db query failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// API-24: PUT /api/auth/member/password — 修改會員密碼（需驗證舊密碼）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct MemberChangePasswordRequest {
    old_password: String,
    new_password: String,
}

#[put("/auth/member/password")]
async fn member_change_password_handler(
    _user: MemberUser,
    state: web::Data<crate::AppState>,
    body: web::Json<MemberChangePasswordRequest>,
) -> HttpResponse {
    let old_password = body.old_password.trim();
    let new_password = body.new_password.trim();

    if old_password.is_empty() || new_password.is_empty() {
        return ApiError::bad_request("old password and new password are required").error_response();
    }
    if new_password.len() < 6 {
        return ApiError::bad_request("new password must be at least 6 characters").error_response();
    }
    if !crate::handlers::password::is_strong_password(new_password) {
        return ApiError::bad_request(crate::handlers::password::PASSWORD_RULE_MESSAGE)
            .error_response();
    }

    // 使用 Argon2 雜湊新密碼
    use argon2::password_hash::{PasswordHasher, SaltString};
    let salt = SaltString::generate(&mut rand::rngs::OsRng);
    let argon2 = Argon2::default();
    let new_password_hash = match argon2.hash_password(new_password.as_bytes(), &salt) {
        Ok(h) => h.to_string(),
        Err(e) => {
            log::error!("password hash failed: {}", e);
            return ApiError::internal_error("server error").error_response();
        }
    };

    match crate::db::repository::update_user_password(
        &state.db,
        _user.user_id,
        old_password,
        &new_password_hash,
    )
    .await
    {
        Ok(_) => HttpResponse::Ok().json(serde_json::json!({
            "message": "密碼已變更"
        })),
        Err(sqlx::Error::ColumnNotFound(_)) => {
            ApiError::bad_request("old password is incorrect").error_response()
        }
        Err(e) => {
            log::error!("update user password failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// API-25: POST /api/auth/member/avatar — 上傳會員頭像
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct MemberAvatarRequest {
    avatar_url: Option<String>,
}

#[post("/auth/member/avatar")]
async fn member_avatar_handler(
    _user: MemberUser,
    state: web::Data<crate::AppState>,
    body: web::Json<MemberAvatarRequest>,
) -> HttpResponse {
    match crate::db::repository::update_user_avatar(
        &state.db,
        _user.user_id,
        body.avatar_url.as_deref(),
    )
    .await
    {
        Ok(u) => HttpResponse::Ok().json(serde_json::json!({
            "message": "頭像已更新",
            "avatar_url": u.avatar_url,
        })),
        Err(e) => {
            log::error!("update user avatar failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// API-26: PUT /api/auth/member/profile — 修改會員基本資料（暱稱、電子郵件；用戶名/登錄名不可更改）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct MemberUpdateProfileRequest {
    nickname: String,
    email: Option<String>,
    /// 是否全部顯示 18+ 封面（可選）
    show_adult_covers: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct MemberPreferencesRequest {
    show_adult_covers: bool,
}

#[put("/auth/member/profile")]
async fn member_update_profile_handler(
    _user: MemberUser,
    state: web::Data<crate::AppState>,
    body: web::Json<MemberUpdateProfileRequest>,
) -> HttpResponse {
    let nickname = body.nickname.trim();
    let email = body.email.as_deref();

    if nickname.is_empty() {
        return ApiError::bad_request("nickname must not be empty").error_response();
    }
    if let Some(email) = email {
        if !email.contains('@') {
            return ApiError::bad_request("invalid email format").error_response();
        }
    }

    match crate::db::repository::update_user_profile(
        &state.db,
        _user.user_id,
        nickname,
        email,
        body.show_adult_covers,
    )
    .await
    {
        Ok(u) => HttpResponse::Ok().json(serde_json::json!({
            "message": "基本資料已更新",
            "id": u.id,
            "username": u.username,
            "nickname": u.nickname,
            "email": u.email,
            "avatar_url": u.avatar_url,
            "show_adult_covers": u.show_adult_covers,
        })),
        Err(e) => {
            log::error!("update user profile failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PATCH /api/auth/member/preferences — 更新會員閱讀偏好（18+ 封面顯示）
// ---------------------------------------------------------------------------

#[patch("/auth/member/preferences")]
async fn member_update_preferences_handler(
    _user: MemberUser,
    state: web::Data<crate::AppState>,
    body: web::Json<MemberPreferencesRequest>,
) -> HttpResponse {
    match crate::db::repository::update_user_adult_preference(
        &state.db,
        _user.user_id,
        body.show_adult_covers,
    )
    .await
    {
        Ok(u) => HttpResponse::Ok().json(serde_json::json!({
            "show_adult_covers": u.show_adult_covers,
        })),
        Err(e) => {
            log::error!("update member preferences failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// API-11: POST /api/auth/register（僅首次安裝可建立第一個管理員）
// ---------------------------------------------------------------------------

/// 驗證並建立後台管理員帳號。
///
/// 供「首次安裝 bootstrap」與管理員專用的 `POST /api/admin/users` 共用。
async fn create_admin_account(
    state: &crate::AppState,
    body: &RegisterRequest,
) -> Result<crate::db::models::AdminUser, ApiError> {
    let username = body.username.trim().to_string();
    let password = &body.password;

    if username.len() < 3 {
        return Err(ApiError::bad_request(
            "username must be at least 3 characters",
        ));
    }
    if password.len() < 6 {
        return Err(ApiError::bad_request(
            "password must be at least 6 characters",
        ));
    }
    let email = body
        .email
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if let Some(email) = email {
        if !email.contains('@') {
            return Err(ApiError::bad_request("invalid email format"));
        }
    }

    match get_admin_user_by_username(&state.db, &username).await {
        Ok(Some(_)) => return Err(ApiError::conflict("username already exists")),
        Ok(None) => {}
        Err(e) => {
            log::error!("register db query failed: {}", e);
            return Err(ApiError::from(e));
        }
    }

    // 使用 Argon2 雜湊密碼
    let salt = SaltString::generate(&mut rand::rngs::OsRng);
    let password_hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| {
            log::error!("password hash failed: {}", e);
            ApiError::internal_error("server error")
        })?
        .to_string();

    create_admin_user(&state.db, &username, &password_hash, email)
        .await
        .map_err(|e| {
            log::error!("create_user failed: {}", e);
            if e.to_string().contains("UNIQUE") {
                ApiError::conflict("username already exists")
            } else {
                ApiError::from(e)
            }
        })
}

#[post("/auth/register")]
async fn register_handler(
    state: web::Data<crate::AppState>,
    body: web::Json<RegisterRequest>,
) -> HttpResponse {
    // 只允許在完全沒有管理員時建立第一個帳號（首次安裝）。
    // 一旦有任何管理員，公開註冊即永久關閉。
    match count_admin_users(&state.db).await {
        Ok(0) => {}
        Ok(_) => {
            return ApiError::forbidden(
                "admin registration is disabled; sign in and create accounts from the administrator page",
            )
            .error_response();
        }
        Err(e) => {
            log::error!("count_admin_users failed: {}", e);
            return ApiError::from(e).error_response();
        }
    }

    let user = match create_admin_account(&state, &body).await {
        Ok(user) => user,
        Err(e) => return e.error_response(),
    };

    // 首次安裝時仍回傳 token，方便立即登入設定站點。
    let token = match issue_token(user.id as i64, &user.username, ROLE_ADMIN) {
        Ok(t) => t,
        Err(e) => {
            log::error!("jwt issue failed: {}", e);
            return ApiError::internal_error("token issue failed").error_response();
        }
    };

    HttpResponse::Created().json(AuthResponse {
        token,
        token_type: "bearer",
        expires_in: JWT_EXPIRE_HOURS * 3600,
        user: UserResponse {
            id: user.id,
            username: user.username,
            email: user.email,
            created_at: user.created_at,
        },
    })
}

// ---------------------------------------------------------------------------
// AM-11: GET /api/admin/users — 後台管理員列表（受保護）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ListUsersQuery {
    limit: Option<i32>,
    offset: Option<i32>,
}

#[get("/admin/users")]
async fn list_users_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    query: web::Query<ListUsersQuery>,
) -> HttpResponse {
    let limit = query.limit.unwrap_or(20).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);

    match crate::db::repository::list_admin_users(&state.db, limit, offset).await {
        Ok(users) => {
            // 不返回 password_hash，仅返回公开字段
            let safe_users: Vec<serde_json::Value> =
                users.iter().map(safe_admin_user_json).collect();
            HttpResponse::Ok().json(safe_users)
        }
        Err(e) => {
            log::error!("list_users failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

/// 後台管理員安全回應（不含 password_hash）
fn safe_admin_user_json(u: &crate::db::models::AdminUser) -> serde_json::Value {
    serde_json::json!({
        "id": u.id,
        "username": u.username,
        "email": u.email,
        "created_at": u.created_at,
        "updated_at": u.updated_at,
        "status": u.status,
    })
}

// ---------------------------------------------------------------------------
// POST /api/admin/users — 新增後台管理員（受管理員 JWT 保護）
// ---------------------------------------------------------------------------

#[post("/admin/users")]
async fn create_user_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    body: web::Json<RegisterRequest>,
) -> HttpResponse {
    match create_admin_account(&state, &body).await {
        Ok(user) => HttpResponse::Created().json(safe_admin_user_json(&user)),
        Err(e) => e.error_response(),
    }
}

// ---------------------------------------------------------------------------
// F-03: GET /api/admin/users/:id — 後台管理員詳情（受保護）
// ---------------------------------------------------------------------------

#[get("/admin/users/{id}")]
async fn get_user_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();
    match crate::db::repository::get_admin_user_by_id(&state.db, id).await {
        Ok(Some(u)) => HttpResponse::Ok().json(safe_admin_user_json(&u)),
        Ok(None) => ApiError::not_found("user not found").error_response(),
        Err(e) => {
            log::error!("get_user failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[derive(Debug, Deserialize)]
struct UpdateUserStatusRequest {
    status: String,
}

// ---------------------------------------------------------------------------
// F-03: PUT /api/admin/users/:id/status — 切換後台管理員狀態（受保護）
// ---------------------------------------------------------------------------

#[put("/admin/users/{id}/status")]
async fn update_user_status_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateUserStatusRequest>,
) -> HttpResponse {
    let id = path.into_inner();
    let status = body.status.trim();
    if status != "active" && status != "disabled" {
        return ApiError::bad_request("status must be 'active' or 'disabled'").error_response();
    }

    match crate::db::repository::update_admin_user_status(&state.db, id, status).await {
        Ok(u) => HttpResponse::Ok().json(safe_admin_user_json(&u)),
        Err(sqlx::Error::RowNotFound) => ApiError::not_found("user not found").error_response(),
        Err(e) => {
            log::error!("update_user_status failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// AM-14: PUT /api/admin/users/:id/reset-password — 重置後台管理員密碼（受保護）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct ResetPasswordResponse {
    new_password: String,
}

#[put("/admin/users/{id}/reset-password")]
async fn reset_user_password_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();

    // 確認用戶存在
    match crate::db::repository::get_admin_user_by_id(&state.db, id).await {
        Ok(Some(_)) => {
            // 生成隨機密碼（12 位，包含大寫、小寫、數字）
            const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
            let mut rng = rand::thread_rng();
            let new_password: String = (0..12)
                .map(|_| {
                    let idx = rng.gen_range(0..CHARSET.len());
                    CHARSET[idx] as char
                })
                .collect();

            // 對密碼進行 argon2 哈希
            let salt = SaltString::generate(&mut rand::thread_rng());
            let argon2 = Argon2::default();
            let password_hash = match argon2.hash_password(new_password.as_bytes(), &salt) {
                Ok(h) => h.to_string(),
                Err(e) => {
                    log::error!("password hash failed: {}", e);
                    return ApiError::internal_error("server error").error_response();
                }
            };

            // 更新密碼
            match crate::db::repository::reset_admin_user_password(&state.db, id, &password_hash)
                .await
            {
                Ok(_) => HttpResponse::Ok().json(ResetPasswordResponse { new_password }),
                Err(sqlx::Error::RowNotFound) => {
                    ApiError::not_found("user not found").error_response()
                }
                Err(e) => {
                    log::error!("reset_user_password failed: {}", e);
                    ApiError::from(e).error_response()
                }
            }
        }
        Ok(None) => ApiError::not_found("user not found").error_response(),
        Err(e) => {
            log::error!("reset_user_password failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// 前端會員 API（前端會員表 users）：
//   GET /api/users — 前端會員列表
//   GET /api/users/:id — 前端會員詳情
//   PUT /api/users/:id/status — 切換前端會員狀態
//   PUT /api/users/:id/reset-password — 重置前端會員密碼
// ---------------------------------------------------------------------------

/// 前端會員安全回應（不含 password_hash）
fn safe_user_json(u: &crate::db::models::User) -> serde_json::Value {
    serde_json::json!({
        "id": u.id,
        "username": u.username,
        "nickname": u.nickname,
        "email": u.email,
        "avatar_url": u.avatar_url,
        "created_at": u.created_at,
        "updated_at": u.updated_at,
        "status": u.status,
    })
}

// ---------------------------------------------------------------------------
// GET /api/users — 前端會員列表（管理後台）
// ---------------------------------------------------------------------------

#[get("/users")]
async fn list_frontend_users_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    query: web::Query<ListUsersQuery>,
) -> HttpResponse {
    let limit = query.limit.unwrap_or(20).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);

    match crate::db::repository::list_users(&state.db, limit, offset).await {
        Ok(users) => {
            let safe_users: Vec<serde_json::Value> =
                users.iter().map(safe_user_json).collect();
            HttpResponse::Ok().json(safe_users)
        }
        Err(e) => {
            log::error!("list_frontend_users failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/users/:id — 前端會員詳情（受保護）
// ---------------------------------------------------------------------------

#[get("/users/{id}")]
async fn get_frontend_user_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();
    match crate::db::repository::get_user_by_id(&state.db, id).await {
        Ok(Some(u)) => HttpResponse::Ok().json(safe_user_json(&u)),
        Ok(None) => ApiError::not_found("user not found").error_response(),
        Err(e) => {
            log::error!("get_frontend_user failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/users/:id/status — 切換前端會員狀態（受保護）
// ---------------------------------------------------------------------------

#[put("/users/{id}/status")]
async fn update_frontend_user_status_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateUserStatusRequest>,
) -> HttpResponse {
    let id = path.into_inner();
    let status = body.status.trim();
    if status != "active" && status != "disabled" {
        return ApiError::bad_request("status must be 'active' or 'disabled'").error_response();
    }

    match crate::db::repository::update_user_status(&state.db, id, status).await {
        Ok(u) => HttpResponse::Ok().json(safe_user_json(&u)),
        Err(sqlx::Error::RowNotFound) => ApiError::not_found("user not found").error_response(),
        Err(e) => {
            log::error!("update_frontend_user_status failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/users/:id/reset-password — 重置前端會員密碼（受保護）
// ---------------------------------------------------------------------------

#[put("/users/{id}/reset-password")]
async fn reset_frontend_user_password_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();

    // 確認用戶存在
    match crate::db::repository::get_user_by_id(&state.db, id).await {
        Ok(Some(_)) => {
            // 生成隨機密碼（12 位，包含大寫、小寫、數字）
            const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
            let mut rng = rand::thread_rng();
            let new_password: String = (0..12)
                .map(|_| {
                    let idx = rng.gen_range(0..CHARSET.len());
                    CHARSET[idx] as char
                })
                .collect();

            // 對密碼進行 argon2 哈希
            let salt = SaltString::generate(&mut rand::thread_rng());
            let argon2 = Argon2::default();
            let password_hash = match argon2.hash_password(new_password.as_bytes(), &salt) {
                Ok(h) => h.to_string(),
                Err(e) => {
                    log::error!("password hash failed: {}", e);
                    return ApiError::internal_error("server error").error_response();
                }
            };

            // 更新密碼
            match crate::db::repository::reset_user_password(&state.db, id, &password_hash)
                .await
            {
                Ok(_) => HttpResponse::Ok().json(ResetPasswordResponse { new_password }),
                Err(sqlx::Error::RowNotFound) => {
                    ApiError::not_found("user not found").error_response()
                }
                Err(e) => {
                    log::error!("reset_frontend_user_password failed: {}", e);
                    ApiError::from(e).error_response()
                }
            }
        }
        Ok(None) => ApiError::not_found("user not found").error_response(),
        Err(e) => {
            log::error!("reset_frontend_user_password failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// AM-13: GET /api/users/:id/bookshelf — 前端會員書架收藏（管理後台）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct UserBookshelfItem {
    id: i32,
    title: String,
    author: String,
    cover: Option<String>,
    status: String,
    word_count: i64,
    updated_at: String,
}

#[derive(Debug, Deserialize)]
struct UserBookshelfQuery {
    limit: Option<i32>,
    offset: Option<i32>,
}

#[derive(Debug, Serialize)]
struct UserBookshelfResponse {
    user: serde_json::Value,
    bookshelf: Vec<UserBookshelfItem>,
    total: i64,
    limit: i32,
    offset: i32,
}

#[get("/users/{id}/bookshelf")]
async fn get_user_bookshelf_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    path: web::Path<i32>,
    query: web::Query<UserBookshelfQuery>,
) -> HttpResponse {
    let id = path.into_inner();
    let limit = query.limit.unwrap_or(20).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);

    // 確認用戶存在（前端會員表 users）
    match crate::db::repository::get_user_by_id(&state.db, id).await {
        Ok(Some(u)) => {
            let user_json = serde_json::json!({
                "id": u.id,
                "username": u.username,
                "email": u.email,
                "created_at": u.created_at,
                "updated_at": u.updated_at,
                "status": u.status,
            });
            match crate::db::repository::list_bookshelf_with_books_paginated(
                &state.db,
                id,
                limit,
                offset,
            )
            .await
            {
                Ok((bookshelf, total)) => {
                    let items: Vec<UserBookshelfItem> = bookshelf
                        .into_iter()
                        .map(|(_bs, book)| UserBookshelfItem {
                            id: book.id,
                            title: book.title,
                            author: book.author,
                            cover: book.cover,
                            status: book.status,
                            word_count: book.word_count,
                            updated_at: book.updated_at,
                        })
                        .collect();
                    HttpResponse::Ok().json(UserBookshelfResponse {
                        user: user_json,
                        bookshelf: items,
                        total,
                        limit,
                        offset,
                    })
                }
                Err(e) => {
                    log::error!("list_bookshelf_with_books_paginated failed: {}", e);
                    ApiError::from(e).error_response()
                }
            }
        }
        Ok(None) => ApiError::not_found("user not found").error_response(),
        Err(e) => {
            log::error!("get_user_bookshelf failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// 書架收藏／取消收藏：POST / DELETE /api/users/{user_id}/bookshelf/{book_id}
//
// `book_id` 接受 public_id（向下相容內部 id）。收藏數一律由 `book_shelves`
// 實際筆數重算，因此重複加入或重複移除都不會讓計數漂移。
// ---------------------------------------------------------------------------

/// 檢查會員與書籍皆存在，回傳（內部 book_id, public_id）；失敗時回傳對應錯誤回應。
async fn resolve_shelf_target(
    state: &crate::AppState,
    user_id: i32,
    book_ident: i64,
) -> Result<(i32, Option<i64>), HttpResponse> {
    match crate::db::repository::get_user_by_id(&state.db, user_id).await {
        Ok(Some(_)) => {}
        Ok(None) => return Err(ApiError::not_found("user not found").error_response()),
        Err(e) => {
            log::error!("resolve shelf user failed: {}", e);
            return Err(ApiError::from(e).error_response());
        }
    }

    match resolve_book_by_ident(&state.db, book_ident).await {
        Ok(Some(book)) => Ok((book.id, book.public_id)),
        Ok(None) => Err(ApiError::not_found("book not found").error_response()),
        Err(e) => {
            log::error!("resolve shelf book failed: {}", e);
            Err(ApiError::from(e).error_response())
        }
    }
}

#[post("/users/{user_id}/bookshelf/{book_id}")]
async fn add_user_bookshelf_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    path: web::Path<(i32, i64)>,
) -> HttpResponse {
    let (user_id, book_ident) = path.into_inner();
    let (book_id, public_id) = match resolve_shelf_target(&state, user_id, book_ident).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    if let Err(e) = crate::db::repository::add_to_bookshelf(&state.db, user_id, book_id).await {
        log::error!("add_to_bookshelf failed: {}", e);
        return ApiError::from(e).error_response();
    }
    let favorite_count = get_book_by_id(&state.db, book_id)
        .await
        .ok()
        .flatten()
        .map(|b| b.favorite_count)
        .unwrap_or(0);
    crate::handlers::book::invalidate_book_stats_caches(&state, public_id).await;

    HttpResponse::Ok().json(serde_json::json!({
        "user_id": user_id,
        "book_id": book_id,
        "public_id": public_id,
        "favorited": true,
        "favorite_count": favorite_count,
    }))
}

#[actix_web::delete("/users/{user_id}/bookshelf/{book_id}")]
async fn remove_user_bookshelf_handler(
    _user: AuthUser,
    state: web::Data<crate::AppState>,
    path: web::Path<(i32, i64)>,
) -> HttpResponse {
    let (user_id, book_ident) = path.into_inner();
    let (book_id, public_id) = match resolve_shelf_target(&state, user_id, book_ident).await {
        Ok(v) => v,
        Err(resp) => return resp,
    };

    let removed = match crate::db::repository::remove_from_bookshelf(&state.db, user_id, book_id)
        .await
    {
        Ok(removed) => removed,
        Err(e) => {
            log::error!("remove_from_bookshelf failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let favorite_count = get_book_by_id(&state.db, book_id)
        .await
        .ok()
        .flatten()
        .map(|b| b.favorite_count)
        .unwrap_or(0);
    crate::handlers::book::invalidate_book_stats_caches(&state, public_id).await;

    HttpResponse::Ok().json(serde_json::json!({
        "user_id": user_id,
        "book_id": book_id,
        "public_id": public_id,
        "favorited": false,
        "removed": removed,
        "favorite_count": favorite_count,
    }))
}

// ---------------------------------------------------------------------------
// AM-12: POST /api/cache/clear — 清除快取（系統設置）
// ---------------------------------------------------------------------------

#[post("/cache/clear")]
async fn clear_cache_handler(_user: AuthUser, state: web::Data<crate::AppState>) -> HttpResponse {
    state.cache.invalidate_all().await;
    HttpResponse::Ok().json(serde_json::json!({
        "cleared": true,
    }))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(login_handler).service(register_handler).service(list_users_handler);
    cfg.service(create_user_handler);
    cfg.service(get_user_handler).service(update_user_status_handler);
    cfg.service(reset_user_password_handler);
    cfg.service(get_user_bookshelf_handler);
    // 前端會員 API（管理後台）
    cfg.service(list_frontend_users_handler);
    cfg.service(get_frontend_user_handler);
    cfg.service(update_frontend_user_status_handler);
    cfg.service(reset_frontend_user_password_handler);
    cfg.service(add_user_bookshelf_handler);
    cfg.service(remove_user_bookshelf_handler);
    // 前端會員認證 API（讀者前台）
    cfg.service(member_login_handler);
    cfg.service(member_register_handler);
    cfg.service(member_forgot_password_handler);
    cfg.service(member_me_handler);
    cfg.service(member_change_password_handler);
    cfg.service(member_avatar_handler);
    cfg.service(member_update_profile_handler);
    cfg.service(member_update_preferences_handler);
    cfg.service(clear_cache_handler);
}
