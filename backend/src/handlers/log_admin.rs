//! 系統日誌 API（管理員專用）
//!
//! - `GET /api/admin/logs`：列出可用日誌檔
//! - `GET /api/admin/logs/{date}`：讀取指定日期日誌尾部
//! - `GET /api/admin/logs/{date}/download`：下載日誌（raw 或 zst）

use actix_web::{get, web, HttpResponse, ResponseError};
use chrono::NaiveDate;
use serde::Deserialize;

use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::logging;

#[derive(Deserialize)]
struct ListQuery {
    #[serde(default)]
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct ReadQuery {
    #[serde(default = "default_tail")]
    tail: usize,
}

fn default_tail() -> usize {
    2000
}

#[derive(Deserialize)]
struct DownloadQuery {
    #[serde(default = "default_format")]
    format: String,
}

fn default_format() -> String {
    "raw".to_string()
}

fn parse_date(s: &str) -> Result<NaiveDate, ApiError> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map_err(|_| ApiError::bad_request("date must be YYYY-MM-DD"))
}

#[get("/admin/logs")]
async fn list_logs_handler(_user: AuthUser, _query: web::Query<ListQuery>) -> HttpResponse {
    match logging::list_log_files() {
        Ok(files) => HttpResponse::Ok().json(serde_json::json!({ "files": files })),
        Err(e) => {
            log::error!("list logs failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

#[get("/admin/logs/{date}")]
async fn read_log_handler(
    _user: AuthUser,
    path: web::Path<String>,
    query: web::Query<ReadQuery>,
) -> HttpResponse {
    let date = match parse_date(&path.into_inner()) {
        Ok(d) => d,
        Err(e) => return e.error_response(),
    };
    let tail = query.tail.clamp(1, 10000);
    match logging::read_log_tail(date, tail) {
        Ok(text) => HttpResponse::Ok()
            .content_type("text/plain; charset=utf-8")
            .body(text),
        Err(e) => {
            if e.kind() == std::io::ErrorKind::NotFound {
                ApiError::not_found("log not found").error_response()
            } else {
                log::error!("read log {} failed: {}", date, e);
                ApiError::from(e).error_response()
            }
        }
    }
}

#[get("/admin/logs/{date}/download")]
async fn download_log_handler(
    _user: AuthUser,
    path: web::Path<String>,
    query: web::Query<DownloadQuery>,
) -> HttpResponse {
    let date = match parse_date(&path.into_inner()) {
        Ok(d) => d,
        Err(e) => return e.error_response(),
    };
    let format = query.format.to_ascii_lowercase();
    match format.as_str() {
        "zst" => {
            // 優先使用既有 .zst；若只有 .log，則壓縮後回傳
            let (path, name, _, is_zst) = match logging::log_download_path(date) {
                Ok(p) => p,
                Err(e) => {
                    if e.kind() == std::io::ErrorKind::NotFound {
                        return ApiError::not_found("log not found").error_response();
                    }
                    return ApiError::from(e).error_response();
                }
            };
            let bytes = if is_zst {
                match std::fs::read(path) {
                    Ok(b) => b,
                    Err(e) => return ApiError::from(e).error_response(),
                }
            } else {
                // 壓縮 .log 內容
                match logging::read_log_bytes(date) {
                    Ok(raw) => match zstd::encode_all(&raw[..], 3) {
                        Ok(b) => b,
                        Err(e) => {
                            log::error!("compress log on download failed: {}", e);
                            return ApiError::internal_error("compress failed").error_response();
                        }
                    },
                    Err(e) => {
                        if e.kind() == std::io::ErrorKind::NotFound {
                            return ApiError::not_found("log not found").error_response();
                        }
                        return ApiError::from(e).error_response();
                    }
                }
            };
            HttpResponse::Ok()
                .content_type("application/zstd")
                .insert_header(("Content-Disposition", format!("attachment; filename=\"{}\"", name)))
                .body(bytes)
        }
        "raw" => match logging::read_log_bytes(date) {
            Ok(bytes) => {
                let name = format!("server-{}.log", date.format("%Y-%m-%d"));
                HttpResponse::Ok()
                    .content_type("text/plain; charset=utf-8")
                    .insert_header((
                        "Content-Disposition",
                        format!("attachment; filename=\"{}\"", name),
                    ))
                    .body(bytes)
            }
            Err(e) => {
                if e.kind() == std::io::ErrorKind::NotFound {
                    ApiError::not_found("log not found").error_response()
                } else {
                    log::error!("read log {} failed: {}", date, e);
                    ApiError::from(e).error_response()
                }
            }
        },
        _ => ApiError::bad_request("format must be raw or zst").error_response(),
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_logs_handler)
        .service(read_log_handler)
        .service(download_log_handler);
}
