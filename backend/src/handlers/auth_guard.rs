//! JWT 驗證器與身分 extractor
//!
//! 兩種身分（2026-11 起）：
//! - `AdminUser`（別名 `AuthUser`）：後台管理員，`role` 為 `admin` 或缺少（舊 token 相容）
//! - `MemberUser`：前台會員，`role` 必須為 `member`，可用 `Authorization: Bearer` 或
//!   `reader_session` httpOnly cookie
//!
//! 驗證規則（HS256、`JWT_SECRET`、7 天過期）：
//! - 缺憑證 → `401 {error:"unauthorized", message:"..."}`
//! - 簽名錯誤／過期 → `401`
//! - 角色不符（member 打管理 API、admin 打會員 API）→ `403`
//! - 帳號不存在或 `status = disabled` → `401` / `403`
//!
//! 重要：管理端 extractor 只接受 `Authorization` 標頭，**不接受 cookie**，
//! 避免讀者 session 被用於後台寫入（CSRF 防線之一）。

use actix_web::http::header::AUTHORIZATION;
use actix_web::{dev::Payload, web, FromRequest, HttpRequest};
use futures_util::future::{ready, LocalBoxFuture};
use futures_util::FutureExt;
use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::Deserialize;

use crate::db::reader_repository::get_member_by_id;
use crate::db::repository::get_admin_user_by_id;
use crate::handlers::error::ApiError;
use crate::AppState;

/// 開發用預設 secret（正式環境請以 `JWT_SECRET` 環境變數注入）
pub(crate) const DEV_JWT_SECRET: &str = "dev-only-hmac-secret-change-in-production";

/// 管理員角色
pub const ROLE_ADMIN: &str = "admin";
/// 前台會員角色
pub const ROLE_MEMBER: &str = "member";

/// 讀者 session cookie 名稱（httpOnly）
pub const READER_SESSION_COOKIE: &str = "reader_session";

/// 取得 JWT secret：優先環境變數 `JWT_SECRET`，缺失時使用開發預設並明確警告（僅警告一次）。
pub fn jwt_secret() -> String {
    match std::env::var("JWT_SECRET") {
        Ok(secret) if !secret.trim().is_empty() => secret,
        _ => {
            static WARN_ONCE: std::sync::Once = std::sync::Once::new();
            WARN_ONCE.call_once(|| {
                eprintln!(
                    "[WARN] JWT_SECRET environment variable not set; using dev-only secret. \
                     Set JWT_SECRET in production!"
                );
            });
            DEV_JWT_SECRET.to_string()
        }
    }
}

/// JWT claims（與 `auth.rs::make_claims` 欄位對應）
#[derive(Debug, Deserialize)]
pub struct Claims {
    pub sub: i64,
    pub username: String,
    /// `admin` / `member`；舊 token 可能沒有此欄位（視為 admin）
    pub role: Option<String>,
    pub iat: i64,
    pub exp: i64,
}

/// 已認證的後台管理員。
#[derive(Debug, Clone)]
pub struct AdminUser {
    pub user_id: i32,
    pub username: String,
}

/// 舊名稱，保留給既有 handler（語意上等於 `AdminUser`）。
pub type AuthUser = AdminUser;

/// 已認證的前台會員。
#[derive(Debug, Clone)]
pub struct MemberUser {
    pub user_id: i32,
    pub username: String,
}

/// 驗證 Bearer Token 字串，回傳 claims；失敗一律轉 `401 unauthorized`。
pub fn verify_bearer_token(token: &str) -> Result<Claims, ApiError> {
    let validation = Validation::new(Algorithm::HS256);
    decode::<Claims>(
        token,
        &DecodingKey::from_secret(jwt_secret().as_bytes()),
        &validation,
    )
    .map(|data| data.claims)
    .map_err(|e| {
        log::warn!("JWT verification failed: {}", e);
        ApiError::unauthorized("invalid or expired token")
    })
}

/// 從 `Authorization` 標頭值驗證（`Bearer <token>`），供 extractor 與測試共用。
pub fn verify_authorization_header(value: Option<&str>) -> Result<Claims, ApiError> {
    let value = value.ok_or_else(|| ApiError::unauthorized("missing authorization header"))?;
    let token = value
        .strip_prefix("Bearer ")
        .ok_or_else(|| ApiError::unauthorized("invalid authorization header"))?;
    if token.trim().is_empty() {
        return Err(ApiError::unauthorized("invalid authorization header"));
    }
    verify_bearer_token(token.trim())
}

fn bearer_claims(req: &HttpRequest) -> Result<Claims, ApiError> {
    let header = req
        .headers()
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    verify_authorization_header(header)
}

fn member_claims(req: &HttpRequest) -> Result<Claims, ApiError> {
    if req.headers().contains_key(AUTHORIZATION) {
        return bearer_claims(req);
    }
    if let Some(cookie) = req.cookie(READER_SESSION_COOKIE) {
        return verify_bearer_token(cookie.value());
    }
    Err(ApiError::unauthorized("missing member session"))
}

impl FromRequest for AdminUser {
    type Error = ApiError;
    type Future = LocalBoxFuture<'static, Result<Self, Self::Error>>;

    fn from_request(req: &HttpRequest, _payload: &mut Payload) -> Self::Future {
        let claims = match bearer_claims(req) {
            Ok(c) => c,
            Err(e) => return ready(Err(e)).boxed_local(),
        };

        // 會員 token（含舊 token 無 role 但 role=member）不可用於管理端
        if claims.role.as_deref() == Some(ROLE_MEMBER) {
            return ready(Err(ApiError::forbidden("admin access required"))).boxed_local();
        }

        let Some(state) = req.app_data::<web::Data<AppState>>().cloned() else {
            return ready(Err(ApiError::internal_error("app state unavailable"))).boxed_local();
        };
        let user_id = claims.sub as i32;
        let username = claims.username;

        async move {
            match get_admin_user_by_id(&state.db, user_id).await {
                Ok(Some(user)) if user.status != "disabled" => {
                    Ok(AdminUser { user_id, username })
                }
                Ok(Some(_)) => Err(ApiError::forbidden("account is disabled")),
                Ok(None) => Err(ApiError::unauthorized("user not found")),
                Err(e) => {
                    log::error!("admin auth db query failed: {}", e);
                    Err(ApiError::from(e))
                }
            }
        }
        .boxed_local()
    }
}

impl FromRequest for MemberUser {
    type Error = ApiError;
    type Future = LocalBoxFuture<'static, Result<Self, Self::Error>>;

    fn from_request(req: &HttpRequest, _payload: &mut Payload) -> Self::Future {
        let claims = match member_claims(req) {
            Ok(c) => c,
            Err(e) => return ready(Err(e)).boxed_local(),
        };

        if claims.role.as_deref() != Some(ROLE_MEMBER) {
            return ready(Err(ApiError::forbidden("member access required"))).boxed_local();
        }

        let Some(state) = req.app_data::<web::Data<AppState>>().cloned() else {
            return ready(Err(ApiError::internal_error("app state unavailable"))).boxed_local();
        };
        let user_id = claims.sub as i32;
        let username = claims.username;

        async move {
            match get_member_by_id(&state.db, user_id).await {
                Ok(Some(user)) if user.status != "disabled" => {
                    Ok(MemberUser { user_id, username })
                }
                Ok(Some(_)) => Err(ApiError::forbidden("account is disabled")),
                Ok(None) => Err(ApiError::unauthorized("user not found")),
                Err(e) => {
                    log::error!("member auth db query failed: {}", e);
                    Err(ApiError::from(e))
                }
            }
        }
        .boxed_local()
    }
}

/// 選用的前台會員身分：有合法 member token 且帳號正常時為 `Some`，
/// 其餘一律視為遊客（**不回應 401**）。
///
/// 供公開端點做「登入則個人化、未登入則回熱榜」的降級，例如
/// `GET /api/reader/for-you`。
#[derive(Debug, Clone)]
pub struct OptionalMember(pub Option<MemberUser>);

impl FromRequest for OptionalMember {
    type Error = ApiError;
    type Future = LocalBoxFuture<'static, Result<Self, Self::Error>>;

    fn from_request(req: &HttpRequest, _payload: &mut Payload) -> Self::Future {
        let claims = match member_claims(req) {
            Ok(claims) if claims.role.as_deref() == Some(ROLE_MEMBER) => claims,
            _ => return ready(Ok(OptionalMember(None))).boxed_local(),
        };

        let Some(state) = req.app_data::<web::Data<AppState>>().cloned() else {
            return ready(Ok(OptionalMember(None))).boxed_local();
        };
        let user_id = claims.sub as i32;
        let username = claims.username;

        async move {
            match get_member_by_id(&state.db, user_id).await {
                Ok(Some(user)) if user.status != "disabled" => Ok(OptionalMember(Some(
                    MemberUser { user_id, username },
                ))),
                Ok(_) => Ok(OptionalMember(None)),
                Err(e) => {
                    // 個人化是加分項，查詢失敗不應讓公開端點失敗
                    log::warn!("optional member lookup failed: {}", e);
                    Ok(OptionalMember(None))
                }
            }
        }
        .boxed_local()
    }
}

// 確保 ApiError 可作為 extractor Error（ResponseError → IntoResponse）
#[allow(dead_code)]
fn _assert_error_into_response() {
    fn assert_impl<T: actix_web::error::ResponseError>() {}
    assert_impl::<ApiError>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handlers::auth::issue_token;
    use actix_web::error::ResponseError;

    #[test]
    fn test_valid_token_verifies() {
        let token = issue_token(42, "tester", ROLE_ADMIN).expect("issue token");
        let claims = verify_bearer_token(&token).expect("verify token");
        assert_eq!(claims.sub, 42);
        assert_eq!(claims.username, "tester");
        assert_eq!(claims.role.as_deref(), Some(ROLE_ADMIN));
    }

    #[test]
    fn test_member_token_roundtrip() {
        let token = issue_token(7, "reader", ROLE_MEMBER).expect("issue token");
        let claims = verify_bearer_token(&token).expect("verify token");
        assert_eq!(claims.role.as_deref(), Some(ROLE_MEMBER));
    }

    #[test]
    fn test_missing_header_is_unauthorized() {
        let err = verify_authorization_header(None).expect_err("should fail");
        assert_eq!(err.error_response().status(), 401);
    }

    #[test]
    fn test_non_bearer_header_is_unauthorized() {
        let err =
            verify_authorization_header(Some("Basic abc")).expect_err("should fail");
        assert_eq!(err.error_response().status(), 401);
    }

    #[test]
    fn test_garbage_token_is_unauthorized() {
        let err = verify_bearer_token("not-a-jwt").expect_err("should fail");
        assert_eq!(err.error_response().status(), 401);
    }

    #[test]
    fn test_tampered_token_is_unauthorized() {
        let token = issue_token(1, "victim", ROLE_ADMIN).expect("issue token");
        let tampered = format!("{}x", token);
        let err = verify_bearer_token(&tampered).expect_err("should fail");
        assert_eq!(err.error_response().status(), 401);
    }

    #[test]
    fn test_expired_token_is_unauthorized() {
        // 以過去時間簽發已過期 token（與正式簽發相同的 secret／演算法）
        use chrono::{Duration, Utc};
        use jsonwebtoken::{encode, EncodingKey, Header};
        use std::collections::BTreeMap;
        let now = Utc::now();
        let mut claims = BTreeMap::new();
        claims.insert("sub".to_string(), serde_json::json!(1));
        claims.insert("username".to_string(), serde_json::json!("tester"));
        claims.insert("role".to_string(), serde_json::json!(ROLE_ADMIN));
        claims.insert(
            "iat".to_string(),
            serde_json::json!((now - Duration::hours(48)).timestamp()),
        );
        claims.insert(
            "exp".to_string(),
            serde_json::json!((now - Duration::hours(24)).timestamp()),
        );
        let token = encode(
            &Header::default(),
            &claims,
            &EncodingKey::from_secret(jwt_secret().as_bytes()),
        )
        .expect("encode expired token");
        let err = verify_bearer_token(&token).expect_err("should fail");
        assert_eq!(err.error_response().status(), 401);
    }
}
