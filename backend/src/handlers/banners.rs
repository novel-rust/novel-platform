#! 輪播圖（Banner）管理 API
//!
//! - `GET /api/banners` — 取得啟用的輪播圖列表（前端首頁用，公開）
//! - `POST /api/banners` — 新增輪播圖（管理後台，需 JWT，multipart 上傳圖片）
//! - `PUT /api/banners/:id/sort` — 更新排序（管理後台，需 JWT）
//! - `PUT /api/banners/:id/status` — 更新啟用/禁用（管理後台，需 JWT）
//! - `DELETE /api/banners/:id` — 刪除輪播圖（管理後台，需 JWT）

use actix_multipart::Multipart;
use actix_web::{delete, get, post, put, web, HttpResponse};
use actix_web::error::ResponseError;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json;
use std::path::PathBuf;

use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::AppState;

const MAX_BANNER_SIZE: usize = 5 * 1024 * 1024; // 5MB
const ALLOWED_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "avif"];

fn banner_dir() -> PathBuf {
    // 優先使用環境變量 BANNER_DIR，否則使用當前工作目錄下的 data/banners
    if let Ok(d) = std::env::var("BANNER_DIR") {
        PathBuf::from(d)
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("data")
            .join("banners")
    }
}

// ---------------------------------------------------------------------------
// GET /api/banners — 取得啟用的輪播圖列表（公開）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
pub struct BannerItem {
    pub id: i32,
    pub image_url: String,
    pub title: Option<String>,
    pub link_url: Option<String>,
    pub sort_order: i32,
    pub is_enabled: bool,
}

#[get("/banners")]
pub async fn list_banners_handler(state: web::Data<AppState>) -> HttpResponse {
    let cache_key = "banners:list";

    // 1. 先從 Moka 快取讀取（無過期時間）
    if let Some(cached) = state.cache.get_banners(cache_key).await {
        match serde_json::from_str::<Vec<BannerItem>>(&cached) {
            Ok(items) => return HttpResponse::Ok().json(items),
            Err(e) => log::error!("failed to parse cached banners: {}", e),
        }
    }

    // 2. 快取未命中，從資料庫讀取
    match crate::db::list_banners_enabled(&state.db).await {
        Ok(banners) => {
            let items: Vec<BannerItem> = banners
                .into_iter()
                .map(|b| BannerItem {
                    id: b.id,
                    image_url: b.image_url,
                    title: b.title,
                    link_url: b.link_url,
                    sort_order: b.sort_order,
                    is_enabled: b.is_enabled,
                })
                .collect();

            // 3. 寫回 Moka 快取（不設過期時間）
            if let Ok(json) = serde_json::to_string(&items) {
                let _ = state.cache.set_banners(cache_key, json).await;
            }

            HttpResponse::Ok().json(items)
        }
        Err(e) => {
            log::error!("list_banners_enabled failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/banners/admin — 取得全部輪播圖（管理後台，含已禁用，需 JWT）
// ---------------------------------------------------------------------------

#[get("/banners/admin")]
pub async fn list_banners_admin_handler(state: web::Data<AppState>) -> HttpResponse {
    match crate::db::list_banners_admin(&state.db).await {
        Ok(banners) => {
            let items: Vec<BannerItem> = banners
                .into_iter()
                .map(|b| BannerItem {
                    id: b.id,
                    image_url: b.image_url,
                    title: b.title,
                    link_url: b.link_url,
                    sort_order: b.sort_order,
                    is_enabled: b.is_enabled,
                })
                .collect();
            HttpResponse::Ok().json(items)
        }
        Err(e) => {
            log::error!("list_banners_admin failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// POST /api/banners — 新增輪播圖（管理後台，需 JWT）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct CreateBannerRequest {
    pub title: Option<String>,
    pub link_url: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct CreateBannerResponse {
    pub id: i32,
    pub image_url: String,
    pub title: Option<String>,
    pub link_url: Option<String>,
    pub sort_order: i32,
    pub is_enabled: bool,
}

#[post("/banners")]
pub async fn create_banner_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    mut payload: Multipart,
) -> HttpResponse {
    // 讀取 multipart 欄位
    let mut image_content: Option<Vec<u8>> = None;
    let mut image_filename: Option<String> = None;
    let mut title: Option<String> = None;
    let mut link_url: Option<String> = None;
    let mut sort_order: i32 = 0;

    while let Some(item) = payload.next().await {
        let mut field = match item {
            Ok(f) => f,
            Err(e) => {
                log::error!("multipart field failed: {}", e);
                return ApiError::bad_request("invalid multipart payload").error_response();
            }
        };
        let field_name = field.name().map(|n| n.to_string()).unwrap_or_default();

        match field_name.as_str() {
            "file" => {
                image_filename = field
                    .content_disposition()
                    .and_then(|cd| cd.get_filename().map(|f| f.to_string()));
                let mut content: Vec<u8> = Vec::new();
                while let Some(chunk) = field.next().await {
                    match chunk {
                        Ok(bytes) => {
                            content.extend_from_slice(&bytes);
                            if content.len() > MAX_BANNER_SIZE {
                                return ApiError::bad_request("image exceeds 5MB limit")
                                    .error_response();
                            }
                        }
                        Err(_) => {
                            return ApiError::bad_request("failed to read uploaded file")
                                .error_response();
                        }
                    }
                }
                image_content = Some(content);
            }
            "title" => {
                let mut text = String::new();
                while let Some(chunk) = field.next().await {
                    match chunk {
                        Ok(bytes) => text.push_str(&String::from_utf8_lossy(&bytes)),
                        Err(_) => {
                            return ApiError::bad_request("failed to read title").error_response();
                        }
                    }
                }
                title = Some(text);
            }
            "link_url" => {
                let mut text = String::new();
                while let Some(chunk) = field.next().await {
                    match chunk {
                        Ok(bytes) => text.push_str(&String::from_utf8_lossy(&bytes)),
                        Err(_) => {
                            return ApiError::bad_request("failed to read link_url").error_response();
                        }
                    }
                }
                link_url = Some(text);
            }
            "sort_order" => {
                let mut text = String::new();
                while let Some(chunk) = field.next().await {
                    match chunk {
                        Ok(bytes) => text.push_str(&String::from_utf8_lossy(&bytes)),
                        Err(_) => {
                            return ApiError::bad_request("failed to read sort_order")
                                .error_response();
                        }
                    }
                }
                sort_order = text.trim().parse().unwrap_or(0);
            }
            _ => {
                // 忽略未知欄位
                let _ = field.next().await;
            }
        }
    }

    let content = match image_content {
        Some(c) if !c.is_empty() => c,
        _ => return ApiError::bad_request("file field is required").error_response(),
    };

    let original = match image_filename {
        Some(name) if !name.trim().is_empty() => name,
        _ => return ApiError::bad_request("file field is required").error_response(),
    };

    let ext = std::path::Path::new(&original)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !ALLOWED_EXTENSIONS.contains(&ext.as_str()) {
        return ApiError::bad_request(
            "only jpg, jpeg, png, webp, gif, avif images are allowed",
        )
        .error_response();
    }

    // 確保目錄存在並儲存
    let dir = banner_dir();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::error!("create banners dir {:?} failed: {}", dir, e);
        return ApiError::internal_error("failed to save banner").error_response();
    }
    let stored_name = format!("{}.{}", uuid::Uuid::new_v4(), ext);
    let stored_path = dir.join(&stored_name);
    if let Err(e) = std::fs::write(&stored_path, &content) {
        log::error!("write banner {:?} failed: {}", stored_path, e);
        return ApiError::internal_error("failed to save banner").error_response();
    }

    let image_url = format!("/banners/{stored_name}");

    // 寫入資料庫
    match crate::db::create_banner(
        &state.db,
        &image_url,
        title.as_deref(),
        link_url.as_deref(),
        sort_order,
    )
    .await
    {
        Ok(banner) => {
            let _ = state.cache.remove_banners("banners:list").await;
            HttpResponse::Created().json(CreateBannerResponse {
                id: banner.id,
                image_url: banner.image_url,
                title: banner.title,
                link_url: banner.link_url,
                sort_order: banner.sort_order,
                is_enabled: banner.is_enabled,
            })
        }
        Err(e) => {
            log::error!("create_banner failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/banners/{id} — 更新輪播圖標題、連結與排序（管理後台，需 JWT）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct UpdateBannerRequest {
    pub title: Option<String>,
    pub link_url: Option<String>,
    pub sort_order: Option<i32>,
}

#[put("/banners/{id}")]
pub async fn update_banner_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateBannerRequest>,
) -> HttpResponse {
    let id = path.into_inner();
    match crate::db::update_banner(
        &state.db,
        id,
        body.title.as_deref(),
        body.link_url.as_deref(),
        body.sort_order,
    )
    .await
    {
        Ok(banner) => {
            let _ = state.cache.remove_banners("banners:list").await;
            HttpResponse::Ok().json(serde_json::json!({
                "id": banner.id,
                "image_url": banner.image_url,
                "title": banner.title,
                "link_url": banner.link_url,
                "sort_order": banner.sort_order,
                "is_enabled": banner.is_enabled,
            }))
        }
        Err(sqlx::Error::RowNotFound) => ApiError::not_found("banner not found").error_response(),
        Err(e) => {
            log::error!("update_banner failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/banners/:id/sort — 更新排序（管理後台，需 JWT）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct UpdateSortRequest {
    pub sort_order: i32,
}

#[put("/banners/{id}/sort")]
pub async fn update_banner_sort_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateSortRequest>,
) -> HttpResponse {
    let id = path.into_inner();
    match crate::db::update_banner_sort(&state.db, id, body.sort_order).await {
        Ok(banner) => {
            let _ = state.cache.remove_banners("banners:list").await;
            HttpResponse::Ok().json(serde_json::json!({
                "id": banner.id,
                "sort_order": banner.sort_order,
            }))
        }
        Err(sqlx::Error::RowNotFound) => ApiError::not_found("banner not found").error_response(),
        Err(e) => {
            log::error!("update_banner_sort failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/banners/:id/status — 更新啟用/禁用（管理後台，需 JWT）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct UpdateStatusRequest {
    pub is_enabled: bool,
}

#[put("/banners/{id}/status")]
pub async fn update_banner_status_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateStatusRequest>,
) -> HttpResponse {
    let id = path.into_inner();
    match crate::db::update_banner_status(&state.db, id, body.is_enabled).await {
        Ok(banner) => {
            let _ = state.cache.remove_banners("banners:list").await;
            HttpResponse::Ok().json(serde_json::json!({
                "id": banner.id,
                "is_enabled": banner.is_enabled,
            }))
        }
        Err(sqlx::Error::RowNotFound) => ApiError::not_found("banner not found").error_response(),
        Err(e) => {
            log::error!("update_banner_status failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// DELETE /api/banners/:id — 刪除輪播圖（管理後台，需 JWT）
// ---------------------------------------------------------------------------

#[delete("/banners/{id}")]
pub async fn delete_banner_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();

    // 先查詢圖片路徑，刪除實體檔案
    let banner = match crate::db::list_banners_admin(&state.db).await {
        Ok(banners) => banners.into_iter().find(|b| b.id == id),
        Err(e) => {
            log::error!("list_banners_admin failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let banner = match banner {
        Some(b) => b,
        None => return ApiError::not_found("banner not found").error_response(),
    };

    // 刪除實體檔案
    let filename = std::path::Path::new(&banner.image_url)
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or("");
    if !filename.is_empty() {
        let file_path = banner_dir().join(filename);
        let _ = std::fs::remove_file(&file_path);
    }

    // 刪除資料庫記錄
    match crate::db::delete_banner(&state.db, id).await {
        Ok(()) => {
            let _ = state.cache.remove_banners("banners:list").await;
            HttpResponse::Ok().json(serde_json::json!({
                "deleted": true,
                "id": id,
            }))
        }
        Err(e) => {
            log::error!("delete_banner failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_banners_handler);
    cfg.service(list_banners_admin_handler);
    cfg.service(create_banner_handler);
    cfg.service(update_banner_handler);
    cfg.service(update_banner_sort_handler);
    cfg.service(update_banner_status_handler);
    cfg.service(delete_banner_handler);
}
