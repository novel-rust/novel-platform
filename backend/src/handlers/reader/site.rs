//! 讀者端站點設定 API
//!
//! - `GET /api/reader/config` — 公開，前端開站時讀取（無需 JWT）
//!   回傳：`{ "contentRatingEnabled": bool }`
//!
//! 設定值由後台「站點設置」透過 `PUT /api/settings` 寫入 `settings` 表，
//! key 為 [`CONTENT_RATING_ENABLED_KEY`]（`"1"` / `"0"`）。

use actix_web::error::ResponseError;
use actix_web::{get, web, HttpResponse};
use serde::Serialize;

use crate::db::repository::get_setting;
use crate::handlers::error::ApiError;
use crate::AppState;

/// `settings` 表中「是否啟用內容分級」的鍵。
pub const CONTENT_RATING_ENABLED_KEY: &str = "content_rating_enabled";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SiteConfigDto {
    content_rating_enabled: bool,
}

/// 解析 settings 中的布林字串（`1` / `true` / `on` 視為啟用）。
fn parse_enabled(value: Option<&str>) -> bool {
    matches!(
        value.map(str::trim),
        Some("1") | Some("true") | Some("on") | Some("yes")
    )
}

#[get("/config")]
async fn get_site_config_handler(state: web::Data<AppState>) -> HttpResponse {
    match get_setting(&state.db, CONTENT_RATING_ENABLED_KEY).await {
        Ok(value) => HttpResponse::Ok().json(SiteConfigDto {
            content_rating_enabled: parse_enabled(value.as_deref()),
        }),
        Err(e) => {
            log::error!("get site config failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(get_site_config_handler);
}

#[cfg(test)]
mod tests {
    use super::parse_enabled;

    #[test]
    fn enabled_values() {
        for value in ["1", "true", "on", "yes", " 1 "] {
            assert!(parse_enabled(Some(value)), "{value} should enable");
        }
    }

    #[test]
    fn disabled_values() {
        for value in [None, Some("0"), Some("false"), Some(""), Some("off")] {
            assert!(!parse_enabled(value), "{value:?} should disable");
        }
    }
}
