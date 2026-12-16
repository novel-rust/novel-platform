//! 封面上傳 API（書籍封面圖片上傳，新圖替換舊圖）
//!
//! - `POST /api/covers` — 上傳封面圖片（受保護，需 JWT）
//!   multipart 表單欄位 `file`；副檔名白名單 jpg/jpeg/png/webp/gif；大小上限 5MB
//!   儲存於 `data/covers/{uuid}.{ext}`，回傳 `{url: "/covers/...", filename}`
//!   書籍表單保存 `cover` 為回傳 URL；再次上傳即以新 URL 覆寫（替換舊封面）
//!
//! 靜態託管：統一入口以 `Files::new("/covers", "data/covers")` 服務本目錄。

use actix_multipart::Multipart;
use actix_web::{delete, get, post, web, HttpResponse};
use actix_web::error::ResponseError;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};

use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::AppState;

const MAX_COVER_SIZE: usize = 5 * 1024 * 1024; // 5MB
const ALLOWED_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "gif", "avif"];

// ---------------------------------------------------------------------------
// POST /api/covers（受保護）
// ---------------------------------------------------------------------------

#[post("/covers")]
async fn upload_cover_handler(
    _user: AuthUser,
    _state: web::Data<AppState>,
    mut payload: Multipart,
) -> HttpResponse {
    // 讀取 file 欄位
    let mut filename: Option<String> = None;
    let mut content: Vec<u8> = Vec::new();

    while let Some(item) = payload.next().await {
        let mut field = match item {
            Ok(f) => f,
            Err(e) => {
                log::error!("multipart field failed: {}", e);
                return ApiError::bad_request("invalid multipart payload").error_response();
            }
        };
        let field_name = field
            .name()
            .map(|n| n.to_string())
            .unwrap_or_default();
        if field_name != "file" {
            continue;
        }
        filename = field
            .content_disposition()
            .and_then(|cd| cd.get_filename().map(|f| f.to_string()));

        while let Some(chunk) = field.next().await {
            match chunk {
                Ok(bytes) => {
                    content.extend_from_slice(&bytes);
                    if content.len() > MAX_COVER_SIZE {
                        return ApiError::bad_request("cover image exceeds 5MB limit")
                            .error_response();
                    }
                }
                Err(e) => {
                    log::error!("multipart chunk failed: {}", e);
                    return ApiError::bad_request("failed to read uploaded file")
                        .error_response();
                }
            }
        }
    }

    let original = match filename {
        Some(name) if !name.trim().is_empty() => name,
        _ => return ApiError::bad_request("file field is required").error_response(),
    };
    if content.is_empty() {
        return ApiError::bad_request("uploaded file is empty").error_response();
    }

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

    // 確保目錄存在並儲存（uuid 檔名避免碰撞與路徑穿越）
    if let Err(e) = std::fs::create_dir_all("data/covers") {
        log::error!("create covers dir failed: {}", e);
        return ApiError::internal_error("failed to save cover").error_response();
    }
    let stored_name = format!("{}.{}", uuid::Uuid::new_v4(), ext);
    let stored_path = format!("data/covers/{stored_name}");
    if let Err(e) = std::fs::write(&stored_path, &content) {
        log::error!("write cover failed: {}", e);
        return ApiError::internal_error("failed to save cover").error_response();
    }

    HttpResponse::Ok().json(serde_json::json!({
        "url": format!("/covers/{stored_name}"),
        "filename": stored_name,
    }))
}

#[derive(Debug, Serialize, Clone)]
pub struct CoverInfo {
    filename: String,
    url: String,
    size: u64,
    modified_at: Option<String>,
    books: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct CoversListResponse {
    covers: Vec<CoverInfo>,
    total: usize,
    limit: usize,
    offset: usize,
}

#[derive(Debug, Deserialize)]
pub struct ListCoversQuery {
    limit: Option<usize>,
    offset: Option<usize>,
    /// all / associated / unassociated
    filter: Option<String>,
}

// ---------------------------------------------------------------------------
// GET /api/covers（受保護）：封面列表（支援分頁與關聯篩選）
// ---------------------------------------------------------------------------

#[get("/covers")]
async fn list_covers_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    query: web::Query<ListCoversQuery>,
) -> HttpResponse {
    let dir = std::path::Path::new("data/covers");
    if !dir.is_dir() {
        return HttpResponse::Ok().json(CoversListResponse {
            covers: Vec::new(),
            total: 0,
            limit: query.limit.unwrap_or(50),
            offset: query.offset.unwrap_or(0),
        });
    }

    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0);
    let filter = query.filter.as_deref().unwrap_or("all");

    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            log::error!("read covers dir failed: {}", e);
            return ApiError::internal_error("failed to list covers").error_response();
        }
    };

    // 先收集所有封面及其關聯書籍
    let mut all_covers: Vec<CoverInfo> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let filename = match path.file_name().and_then(|f| f.to_str()) {
            Some(f) => f.to_string(),
            None => continue,
        };
        let url = format!("/covers/{filename}");
        let metadata = entry.metadata().ok();
        let size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified_at = metadata
            .and_then(|m| m.modified().ok())
            .map(|t| {
                let dt: chrono::DateTime<chrono::Utc> = t.into();
                dt.format("%Y-%m-%d %H:%M:%S").to_string()
            });

        // 關聯書籍（cover 欄位等於 url）
        let books: Vec<serde_json::Value> = match sqlx::query_as::<_, (i32, String)>(
            "SELECT id, title FROM books WHERE cover = ?1 ORDER BY id",
        )
        .bind(&url)
        .fetch_all(&state.db)
        .await
        {
            Ok(rows) => rows
                .into_iter()
                .map(|(id, title)| serde_json::json!({"id": id, "title": title}))
                .collect(),
            Err(e) => {
                log::error!("list cover books failed: {}", e);
                Vec::new()
            }
        };

        all_covers.push(CoverInfo {
            filename,
            url,
            size,
            modified_at,
            books,
        });
    }

    // 依篩選條件過濾
    let filtered: Vec<CoverInfo> = match filter {
        "associated" => all_covers
            .into_iter()
            .filter(|c| !c.books.is_empty())
            .collect(),
        "unassociated" => all_covers
            .into_iter()
            .filter(|c| c.books.is_empty())
            .collect(),
        _ => all_covers,
    };

    let total = filtered.len();
    let start = offset.min(total);
    let end = (start + limit).min(total);
    let mut covers: Vec<CoverInfo> = filtered[start..end].to_vec();
    covers.sort_by(|a, b| a.filename.cmp(&b.filename));

    HttpResponse::Ok().json(CoversListResponse {
        covers,
        total,
        limit,
        offset,
    })
}

// ---------------------------------------------------------------------------
// DELETE /api/covers/:filename（受保護）：僅刪無關聯封面
// ---------------------------------------------------------------------------

#[delete("/covers/{filename}")]
async fn delete_cover_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<String>,
) -> HttpResponse {
    let filename = path.into_inner();
    // 防路徑穿越：僅允許單一檔名
    if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        return ApiError::bad_request("invalid filename").error_response();
    }
    let url = format!("/covers/{filename}");

    // 關聯檢查：仍被書籍引用者禁止刪除
    let associated: Option<(i32, String)> =
        match sqlx::query_as::<_, (i32, String)>(
            "SELECT id, title FROM books WHERE cover = ?1 LIMIT 1",
        )
        .bind(&url)
        .fetch_optional(&state.db)
        .await
        {
            Ok(row) => row,
            Err(e) => {
                log::error!("check cover association failed: {}", e);
                return ApiError::from(e).error_response();
            }
        };
    if let Some((book_id, title)) = associated {
        return ApiError::conflict(format!(
            "cover is associated with book {book_id} (《{title}》), cannot delete"
        ))
        .error_response();
    }

    let file_path = format!("data/covers/{filename}");
    match std::fs::remove_file(&file_path) {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({
            "deleted": true,
            "filename": filename,
        })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            ApiError::not_found("cover not found").error_response()
        }
        Err(e) => {
            log::error!("delete cover failed: {}", e);
            ApiError::internal_error("failed to delete cover").error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(upload_cover_handler);
    cfg.service(list_covers_handler);
    cfg.service(delete_cover_handler);
}
