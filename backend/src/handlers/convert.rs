//! 文字繁簡轉換 API（後台章節編輯用）
//!
//! - `POST /api/tools/convert`（受保護，需 JWT）
//!   body: `{ "text": "...", "mode": "s2twp" | "tw2sp" | "none" }`
//!   response: `{ "text": "..." }`
//!
//! - `s2twp`：簡體 → 繁體（臺灣，含慣用詞彙轉換）
//! - `tw2sp`：繁體（臺灣，含慣用詞彙）→ 簡體
//! - `none` / 空字串：原樣回傳（默認不做任何處理）

use actix_web::{post, web, HttpResponse};
use actix_web::error::ResponseError;
use ferrous_opencc::{config::BuiltinConfig, OpenCC};
use serde::Deserialize;
use std::sync::OnceLock;

use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;

/// 全域共享的 s2twp 轉換器（初始化一次）
fn s2twp() -> &'static OpenCC {
    static INST: OnceLock<OpenCC> = OnceLock::new();
    INST.get_or_init(|| {
        OpenCC::from_config(BuiltinConfig::S2twp).expect("Failed to init OpenCC S2twp")
    })
}

/// 全域共享的 tw2sp 轉換器（初始化一次）
fn tw2sp() -> &'static OpenCC {
    static INST: OnceLock<OpenCC> = OnceLock::new();
    INST.get_or_init(|| {
        OpenCC::from_config(BuiltinConfig::Tw2sp).expect("Failed to init OpenCC Tw2sp")
    })
}

#[derive(Debug, Deserialize)]
struct ConvertRequest {
    #[serde(default)]
    text: String,
    #[serde(default)]
    mode: String,
}

#[post("/tools/convert")]
async fn convert_handler(
    _user: AuthUser,
    body: web::Json<ConvertRequest>,
) -> HttpResponse {
    let mode = body.mode.trim().to_ascii_lowercase();
    let converted = match mode.as_str() {
        "" | "none" => body.text.clone(),
        "s2twp" => s2twp().convert(&body.text),
        "tw2sp" => tw2sp().convert(&body.text),
        _ => {
            return ApiError::bad_request("mode must be 's2twp', 'tw2sp' or 'none'")
                .error_response();
        }
    };

    HttpResponse::Ok().json(serde_json::json!({ "text": converted }))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(convert_handler);
}
