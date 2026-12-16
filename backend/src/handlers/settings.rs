//! 站點設置 API（G-03）
//!
//! - `GET /api/settings` — 取得全部設置（受保護，需 JWT，見 B-01）
//!   回傳扁平物件：`{ "<key>": "<value>", ... }`
//! - `PUT /api/settings` — upsert 設置（受保護）
//!   請求：扁平物件，值必須為字串；空物件 → 400
//!
//! 錯誤回傳一律使用 `ApiError`（E-02 統一 `{error, message}` 形狀）。

use actix_web::{get, put, web, HttpResponse};
use actix_web::error::ResponseError;
use serde_json::Value;
use std::collections::BTreeMap;

use crate::db::{list_settings, set_setting};
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::AppState;

// ---------------------------------------------------------------------------
// G-03: GET /api/settings（受保護）
// ---------------------------------------------------------------------------

#[get("/settings")]
async fn get_settings_handler(_user: AuthUser, state: web::Data<AppState>) -> HttpResponse {
    match list_settings(&state.db).await {
        Ok(rows) => {
            let map: BTreeMap<String, String> = rows.into_iter().collect();
            HttpResponse::Ok().json(map)
        }
        Err(e) => {
            log::error!("list_settings failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// G-03: PUT /api/settings（受保護）
// ---------------------------------------------------------------------------

#[put("/settings")]
async fn update_settings_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<Value>,
) -> HttpResponse {
    let obj = match body.as_object() {
        Some(o) => o,
        None => {
            return ApiError::bad_request("settings body must be a JSON object").error_response();
        }
    };
    if obj.is_empty() {
        return ApiError::bad_request("settings must not be empty").error_response();
    }

    // 驗證：key 非空、value 必須為字串
    for (key, value) in obj.iter() {
        if key.trim().is_empty() {
            return ApiError::bad_request("setting key must not be empty").error_response();
        }
        if !value.is_string() {
            return ApiError::bad_request(format!("setting '{key}' must be a string"))
                .error_response();
        }
    }

    for (key, value) in obj.iter() {
        if let Err(e) = set_setting(&state.db, key, value.as_str().unwrap()).await {
            log::error!("set_setting failed: {}", e);
            return ApiError::from(e).error_response();
        }
    }

    // 回傳更新後全部設置
    match list_settings(&state.db).await {
        Ok(rows) => {
            let map: BTreeMap<String, String> = rows.into_iter().collect();
            HttpResponse::Ok().json(map)
        }
        Err(e) => {
            log::error!("list_settings failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(get_settings_handler).service(update_settings_handler);
}
