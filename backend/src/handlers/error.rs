//! 統一錯誤處理
//!
//! - API-12: 實作錯誤處理中間件，統一 API 錯誤回傳格式（JSON + HTTP 狀態碼）
//!
//! ##  canonical 錯誤形狀（E-01 定義）
//!
//! 所有 API 錯誤回傳統一為 JSON：
//!
//! ```json
//! { "error": "<error_type>", "message": "<人類可讀訊息>" }
//! ```
//!
//! | HTTP | `error` | `ApiError` |
//! |------|---------|------------|
//! | 400 | `bad_request` | `BadRequest` |
//! | 404 | `not_found` | `NotFound` |
//! | 409 | `conflict` | `Conflict` |
//! | 401 | `unauthorized` | `Unauthorized` |
//! | 403 | `forbidden` | `Forbidden` |
//! | 500 | `internal_server_error` | `InternalServerError` |
//! | 500 | `database_error` | `DatabaseError` |
//! | 500 | `storage_error` | `StorageError` |
//!
//! 前端讀取規則：`err.response.data.message ?? err.response.data.error`。
//!
//! E-02 後所有 handler 均已改用 `ApiError`；新增 handler 一律使用 `ApiError`，勿再手寫錯誤 JSON。

use actix_web::{HttpResponse, error::ResponseError};
use std::io;
use serde_json::json;
use std::fmt;

/// 統一 API 錯誤類型
#[derive(Debug)]
pub enum ApiError {
    BadRequest(String),
    NotFound(String),
    Conflict(String),
    Unauthorized(String),
    Forbidden(String),
    TooManyRequests(String),
    InternalServerError(String),
    DatabaseError(sqlx::Error),
    StorageError(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::BadRequest(msg) => write!(f, "bad request: {}", msg),
            ApiError::NotFound(msg) => write!(f, "not found: {}", msg),
            ApiError::Conflict(msg) => write!(f, "conflict: {}", msg),
            ApiError::Unauthorized(msg) => write!(f, "unauthorized: {}", msg),
            ApiError::Forbidden(msg) => write!(f, "forbidden: {}", msg),
            ApiError::TooManyRequests(msg) => write!(f, "too many requests: {}", msg),
            ApiError::InternalServerError(msg) => write!(f, "internal server error: {}", msg),
            ApiError::DatabaseError(e) => write!(f, "database error: {}", e),
            ApiError::StorageError(msg) => write!(f, "storage error: {}", msg),
        }
    }
}

impl std::error::Error for ApiError {}


impl From<io::Error> for ApiError {
    fn from(err: io::Error) -> Self {
        ApiError::storage_error(err.to_string())
    }
}
impl From<sqlx::Error> for ApiError {
    fn from(err: sqlx::Error) -> Self {
        ApiError::DatabaseError(err)
    }
}

impl ResponseError for ApiError {
    fn error_response(&self) -> HttpResponse {
        let (status, error_type, message) = match self {
            ApiError::BadRequest(msg) => (
                actix_web::http::StatusCode::BAD_REQUEST,
                "bad_request",
                msg.clone(),
            ),
            ApiError::NotFound(msg) => (
                actix_web::http::StatusCode::NOT_FOUND,
                "not_found",
                msg.clone(),
            ),
            ApiError::Conflict(msg) => (
                actix_web::http::StatusCode::CONFLICT,
                "conflict",
                msg.clone(),
            ),
            ApiError::Unauthorized(msg) => (
                actix_web::http::StatusCode::UNAUTHORIZED,
                "unauthorized",
                msg.clone(),
            ),
            ApiError::Forbidden(msg) => (
                actix_web::http::StatusCode::FORBIDDEN,
                "forbidden",
                msg.clone(),
            ),
            ApiError::TooManyRequests(msg) => (
                actix_web::http::StatusCode::TOO_MANY_REQUESTS,
                "too_many_requests",
                msg.clone(),
            ),
            ApiError::InternalServerError(msg) => (
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "internal_server_error",
                msg.clone(),
            ),
            ApiError::DatabaseError(e) => (
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "database_error",
                e.to_string(),
            ),
            ApiError::StorageError(msg) => (
                actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
                "storage_error",
                msg.clone(),
            ),
        };

        log::error!("API error: {} - {}", error_type, message);

        HttpResponse::build(status).json(json!({
            "error": error_type,
            "message": message,
        }))
    }
}

/// 快速建構 helper
impl ApiError {
    pub fn bad_request(msg: impl Into<String>) -> Self {
        ApiError::BadRequest(msg.into())
    }
    pub fn not_found(msg: impl Into<String>) -> Self {
        ApiError::NotFound(msg.into())
    }
    pub fn conflict(msg: impl Into<String>) -> Self {
        ApiError::Conflict(msg.into())
    }
    pub fn unauthorized(msg: impl Into<String>) -> Self {
        ApiError::Unauthorized(msg.into())
    }
    pub fn forbidden(msg: impl Into<String>) -> Self {
        ApiError::Forbidden(msg.into())
    }
    pub fn too_many_requests(msg: impl Into<String>) -> Self {
        ApiError::TooManyRequests(msg.into())
    }
    pub fn internal_error(msg: impl Into<String>) -> Self {
        ApiError::InternalServerError(msg.into())
    }
    pub fn database_error(err: sqlx::Error) -> Self {
        ApiError::DatabaseError(err)
    }
    pub fn storage_error(msg: impl Into<String>) -> Self {
        ApiError::StorageError(msg.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::http::StatusCode;

    /// E-04：各變體的 HTTP 狀態碼對照（JSON 形狀 `{error, message}` 由實測冒煙覆蓋）
    #[test]
    fn test_error_status_mapping() {
        assert_eq!(
            ApiError::bad_request("x").error_response().status(),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(
            ApiError::not_found("x").error_response().status(),
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            ApiError::conflict("x").error_response().status(),
            StatusCode::CONFLICT
        );
        assert_eq!(
            ApiError::unauthorized("x").error_response().status(),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            ApiError::forbidden("x").error_response().status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            ApiError::internal_error("x").error_response().status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
        assert_eq!(
            ApiError::storage_error("x").error_response().status(),
            StatusCode::INTERNAL_SERVER_ERROR
        );
    }
}
