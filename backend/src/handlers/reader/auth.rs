//! 前台會員認證
//!
//! - `POST /api/reader/auth/register` — 註冊（users 表）
//! - `POST /api/reader/auth/login` — 登入
//! - `POST /api/reader/auth/logout` — 登出（清除 cookie）
//! - `GET  /api/reader/auth/session` — 目前登入者
//!
//! Token 同時以兩種方式提供：
//! - `reader_session` httpOnly cookie（瀏覽器預設）
//! - 回應中的 `token`（供 API client / 測試使用；可改用 `Authorization: Bearer`）

use actix_web::cookie::{time::Duration as CookieDuration, Cookie, SameSite};
use actix_web::error::ResponseError;
use actix_web::{get, post, web, HttpRequest, HttpResponse};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use serde::{Deserialize, Serialize};

use crate::db::reader_repository::{
    create_member, get_member_by_id, get_member_by_username, touch_member_login, MemberRow,
};
use crate::handlers::auth::{issue_token, JWT_EXPIRE_HOURS};
use crate::handlers::auth_guard::{MemberUser, READER_SESSION_COOKIE, ROLE_MEMBER};
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::iso8601;
use crate::AppState;

#[derive(Debug, Deserialize)]
struct RegisterRequest {
    username: String,
    password: String,
    email: Option<String>,
    nickname: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemberProfile {
    id: i32,
    username: String,
    nickname: Option<String>,
    email: Option<String>,
    avatar_url: Option<String>,
    created_at: String,
    show_adult_covers: bool,
}

impl From<MemberRow> for MemberProfile {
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

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MemberAuthResponse {
    token: String,
    token_type: &'static str,
    expires_in: i64,
    user: MemberProfile,
}

#[derive(Debug, Serialize)]
struct SessionResponse {
    user: MemberProfile,
}

fn session_cookie(req: &HttpRequest, token: Option<&str>) -> Cookie<'static> {
    let secure = req.connection_info().scheme() == "https";
    match token {
        Some(value) => Cookie::build(READER_SESSION_COOKIE, value.to_string())
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .secure(secure)
            .max_age(CookieDuration::days(7))
            .finish(),
        None => Cookie::build(READER_SESSION_COOKIE, "")
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .secure(secure)
            .max_age(CookieDuration::seconds(0))
            .finish(),
    }
}

fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut rand::rngs::OsRng);
    Ok(Argon2::default()
        .hash_password(password.as_bytes(), &salt)?
        .to_string())
}

fn verify_password(password: &str, stored: &str) -> bool {
    match PasswordHash::new(stored) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(e) => {
            log::error!("invalid stored member password hash: {}", e);
            false
        }
    }
}

fn valid_email(email: &str) -> bool {
    email.contains('@') && !email.starts_with('@') && !email.ends_with('@')
}

// ---------------------------------------------------------------------------
// POST /api/reader/auth/register
// ---------------------------------------------------------------------------

#[post("/auth/register")]
async fn register_handler(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<RegisterRequest>,
) -> HttpResponse {
    let username = body.username.trim().to_string();
    let password = &body.password;

    if username.len() < 3 {
        return ApiError::bad_request("username must be at least 3 characters").error_response();
    }
    if password.len() < 6 {
        return ApiError::bad_request("password must be at least 6 characters").error_response();
    }
    let email = body
        .email
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if let Some(email) = email {
        if !valid_email(email) {
            return ApiError::bad_request("invalid email format").error_response();
        }
    }

    let nickname = body
        .nickname
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty());
    if let Some(nickname) = nickname {
        if nickname.chars().count() > 32 {
            return ApiError::bad_request("nickname must be at most 32 characters")
                .error_response();
        }
    }

    match get_member_by_username(&state.db, &username).await {
        Ok(Some(_)) => {
            return ApiError::conflict("username already exists").error_response();
        }
        Ok(None) => {}
        Err(e) => {
            log::error!("member register query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    }

    let password_hash = match hash_password(password) {
        Ok(hash) => hash,
        Err(e) => {
            log::error!("member password hash failed: {}", e);
            return ApiError::internal_error("server error").error_response();
        }
    };

    let member = match create_member(
        &state.db,
        &username,
        &password_hash,
        email,
        nickname,
    )
    .await
    {
        Ok(member) => member,
        Err(e) => {
            log::error!("create_member failed: {}", e);
            if e.to_string().contains("UNIQUE") {
                return ApiError::conflict("username already exists").error_response();
            }
            return ApiError::from(e).error_response();
        }
    };

    if let Err(e) = touch_member_login(&state.db, member.id).await {
        log::warn!("touch_member_login failed: {}", e);
    }

    let token = match issue_token(member.id as i64, &member.username, ROLE_MEMBER) {
        Ok(token) => token,
        Err(e) => {
            log::error!("member jwt issue failed: {}", e);
            return ApiError::internal_error("token issue failed").error_response();
        }
    };

    HttpResponse::Created()
        .cookie(session_cookie(&req, Some(&token)))
        .json(MemberAuthResponse {
            token,
            token_type: "bearer",
            expires_in: JWT_EXPIRE_HOURS * 3600,
            user: member.into(),
        })
}

// ---------------------------------------------------------------------------
// POST /api/reader/auth/login
// ---------------------------------------------------------------------------

#[post("/auth/login")]
async fn login_handler(
    req: HttpRequest,
    state: web::Data<AppState>,
    body: web::Json<LoginRequest>,
) -> HttpResponse {
    let username = body.username.trim();
    let password = &body.password;

    if username.is_empty() || password.is_empty() {
        return ApiError::bad_request("username and password are required").error_response();
    }

    let member = match get_member_by_username(&state.db, username).await {
        Ok(Some(member)) => member,
        Ok(None) => return ApiError::unauthorized("invalid credentials").error_response(),
        Err(e) => {
            log::error!("member login query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    if member.status == "disabled" {
        return ApiError::forbidden("account is disabled").error_response();
    }

    if !verify_password(password, &member.password_hash) {
        return ApiError::unauthorized("invalid credentials").error_response();
    }

    if let Err(e) = touch_member_login(&state.db, member.id).await {
        log::warn!("touch_member_login failed: {}", e);
    }

    let token = match issue_token(member.id as i64, &member.username, ROLE_MEMBER) {
        Ok(token) => token,
        Err(e) => {
            log::error!("member jwt issue failed: {}", e);
            return ApiError::internal_error("token issue failed").error_response();
        }
    };

    HttpResponse::Ok()
        .cookie(session_cookie(&req, Some(&token)))
        .json(MemberAuthResponse {
            token,
            token_type: "bearer",
            expires_in: JWT_EXPIRE_HOURS * 3600,
            user: member.into(),
        })
}

// ---------------------------------------------------------------------------
// POST /api/reader/auth/logout
// ---------------------------------------------------------------------------

#[post("/auth/logout")]
async fn logout_handler(req: HttpRequest) -> HttpResponse {
    HttpResponse::Ok()
        .cookie(session_cookie(&req, None))
        .json(serde_json::json!({ "ok": true }))
}

// ---------------------------------------------------------------------------
// GET /api/reader/auth/session
// ---------------------------------------------------------------------------

#[get("/auth/session")]
async fn session_handler(
    member: MemberUser,
    state: web::Data<AppState>,
) -> HttpResponse {
    match get_member_by_id(&state.db, member.user_id).await {
        Ok(Some(row)) => HttpResponse::Ok().json(SessionResponse {
            user: row.into(),
        }),
        Ok(None) => ApiError::unauthorized("user not found").error_response(),
        Err(e) => {
            log::error!("member session query failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(register_handler)
        .service(login_handler)
        .service(logout_handler)
        .service(session_handler);
}
