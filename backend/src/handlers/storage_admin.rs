//! 文本儲存管理 API（後台）
//!
//! - `GET    /api/storage/stats`            — 檔案 / 索引 / 章節 / 備份統計
//! - `POST   /api/storage/scan`             — dry-run 掃描（不寫檔）
//! - `POST   /api/storage/rebuild`          — 啟動背景重建（202）
//! - `GET    /api/storage/rebuild/status`   — 重建進度
//! - `DELETE /api/storage/backups/{name}`   — 刪除備份檔
//!
//! 設計詳見 `docs/STORAGE_DEDUP_AND_REBUILD.md`。

use actix_web::{delete, get, post, web, HttpResponse, ResponseError};
use serde::{Deserialize, Serialize};

use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::storage::RebuildStatus;
use crate::AppState;

/// `book.dat` 備份檔前綴
const BACKUP_PREFIX: &str = "book.dat.bak-";

#[derive(Debug, Clone, Serialize)]
pub struct BackupFile {
    pub name: String,
    pub size: u64,
    pub modified_at: String,
}

/// `GET /api/storage/stats`
#[derive(Debug, Serialize)]
pub struct StorageStats {
    pub dat_size: u64,
    pub index_size: u64,
    pub index_capacity: u64,
    pub index_count: u64,
    pub index_load_factor: f64,
    pub chapters: i64,
    pub chapters_with_content: i64,
    pub live_bytes: i64,
    pub unique_bytes: i64,
    pub duplicate_bytes: i64,
    pub orphan_bytes: i64,
    pub backups: Vec<BackupFile>,
    pub chapter_cache: crate::cache::ChapterCacheStats,
    pub dedup_appends: u64,
    pub dedup_hits: u64,
    pub rebuild: RebuildStatus,
}

/// `POST /api/storage/scan`
#[derive(Debug, Serialize)]
pub struct ScanResult {
    pub dat_size: u64,
    pub chapters: i64,
    pub chapters_with_content: i64,
    pub live_bytes: i64,
    pub unique_bytes: i64,
    pub duplicate_bytes: i64,
    pub orphan_bytes: i64,
    pub invalid_chapters: i64,
    pub estimated_new_size: i64,
    pub estimated_saved_bytes: i64,
}

#[derive(Debug, Deserialize)]
pub struct RebuildRequest {
    #[serde(default)]
    pub keep_backup: Option<bool>,
}

// ---------------------------------------------------------------------------
// 共用統計
// ---------------------------------------------------------------------------

struct ChapterTotals {
    chapters: i64,
    with_content: i64,
    live_bytes: i64,
    unique_bytes: i64,
}

async fn chapter_totals(state: &AppState) -> Result<ChapterTotals, sqlx::Error> {
    let chapters: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chapters")
        .fetch_one(&state.db)
        .await?;
    let with_content: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM chapters WHERE content_length > 0")
            .fetch_one(&state.db)
            .await?;
    let live_bytes: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(content_length), 0) FROM chapters WHERE content_length > 0",
    )
    .fetch_one(&state.db)
    .await?;
    let unique_bytes: i64 = sqlx::query_scalar(
        "SELECT COALESCE(SUM(content_length), 0) FROM (
             SELECT DISTINCT content_offset, content_length
             FROM chapters WHERE content_length > 0
         )",
    )
    .fetch_one(&state.db)
    .await?;

    Ok(ChapterTotals {
        chapters,
        with_content,
        live_bytes,
        unique_bytes,
    })
}

fn list_backups(state: &AppState) -> Vec<BackupFile> {
    let dir = match state.storage.dat_path().parent() {
        Some(dir) => dir,
        None => return Vec::new(),
    };

    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !name.starts_with(BACKUP_PREFIX) {
                continue;
            }
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let modified_at = meta
                .modified()
                .ok()
                .map(|t| {
                    let dt: chrono::DateTime<chrono::Local> = t.into();
                    dt.format("%Y-%m-%d %H:%M:%S").to_string()
                })
                .unwrap_or_default();
            out.push(BackupFile {
                name,
                size: meta.len(),
                modified_at,
            });
        }
    }
    out.sort_by(|a, b| b.name.cmp(&a.name));
    out
}

// ---------------------------------------------------------------------------
// GET /api/storage/stats
// ---------------------------------------------------------------------------

#[get("/storage/stats")]
pub async fn storage_stats_handler(_user: AuthUser, state: web::Data<AppState>) -> HttpResponse {
    let totals = match chapter_totals(&state).await {
        Ok(v) => v,
        Err(e) => {
            log::error!("storage stats query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let index = state.storage.index_stats();
    let dat_size = state.storage.dat_len();
    let (appends, hits) = state.storage.dedup_counters();
    let chapter_cache = state.cache.chapter_stats();

    // 孤兒位元組 = 檔案大小 - 去重後仍被引用的位元組
    let orphan_bytes = (dat_size as i64 - totals.unique_bytes).max(0);

    HttpResponse::Ok().json(StorageStats {
        dat_size,
        index_size: index.file_size,
        index_capacity: index.capacity,
        index_count: index.count,
        index_load_factor: index.load_factor(),
        chapters: totals.chapters,
        chapters_with_content: totals.with_content,
        live_bytes: totals.live_bytes,
        unique_bytes: totals.unique_bytes,
        duplicate_bytes: (totals.live_bytes - totals.unique_bytes).max(0),
        orphan_bytes,
        backups: list_backups(&state),
        chapter_cache,
        dedup_appends: appends,
        dedup_hits: hits,
        rebuild: state.rebuild.status(),
    })
}

// ---------------------------------------------------------------------------
// POST /api/storage/scan（dry-run）
// ---------------------------------------------------------------------------

#[post("/storage/scan")]
pub async fn storage_scan_handler(_user: AuthUser, state: web::Data<AppState>) -> HttpResponse {
    let totals = match chapter_totals(&state).await {
        Ok(v) => v,
        Err(e) => {
            log::error!("storage scan query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let dat_size = state.storage.dat_len();
    let invalid_chapters: i64 = match sqlx::query_scalar(
        "SELECT COUNT(*) FROM chapters
         WHERE content_length > 0
           AND (content_offset < 0 OR content_offset + content_length > ?1)",
    )
    .bind(dat_size as i64)
    .fetch_one(&state.db)
    .await
    {
        Ok(v) => v,
        Err(e) => {
            log::error!("storage scan invalid query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 重建後大小 ≈ 去重後仍被引用的位元組（無效章節會被寫回 0/0）
    let estimated_new_size = totals.unique_bytes;
    HttpResponse::Ok().json(ScanResult {
        dat_size,
        chapters: totals.chapters,
        chapters_with_content: totals.with_content,
        live_bytes: totals.live_bytes,
        unique_bytes: totals.unique_bytes,
        duplicate_bytes: (totals.live_bytes - totals.unique_bytes).max(0),
        orphan_bytes: (dat_size as i64 - totals.unique_bytes).max(0),
        invalid_chapters,
        estimated_new_size,
        estimated_saved_bytes: (dat_size as i64 - estimated_new_size).max(0),
    })
}

// ---------------------------------------------------------------------------
// POST /api/storage/rebuild（背景任務）
// ---------------------------------------------------------------------------

#[post("/storage/rebuild")]
pub async fn storage_rebuild_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: Option<web::Json<RebuildRequest>>,
) -> HttpResponse {
    let keep_backup = body
        .and_then(|b| b.into_inner().keep_backup)
        .unwrap_or(true);

    if !state.rebuild.try_begin() {
        return ApiError::conflict("storage rebuild is already running").error_response();
    }

    let storage = state.storage.clone();
    let db = state.db.clone();
    let rebuild_state = state.rebuild.clone();

    tokio::spawn(async move {
        if let Err(e) =
            crate::storage::rebuild::rebuild_storage(&storage, &db, keep_backup, rebuild_state.clone())
                .await
        {
            log::error!("storage rebuild failed: {e}");
            rebuild_state.finish_err(e);
        }
    });

    HttpResponse::Accepted().json(serde_json::json!({
        "started": true,
        "keep_backup": keep_backup,
    }))
}

// ---------------------------------------------------------------------------
// GET /api/storage/rebuild/status
// ---------------------------------------------------------------------------

#[get("/storage/rebuild/status")]
pub async fn storage_rebuild_status_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
) -> HttpResponse {
    HttpResponse::Ok().json(state.rebuild.status())
}

// ---------------------------------------------------------------------------
// DELETE /api/storage/backups/{name}
// ---------------------------------------------------------------------------

#[delete("/storage/backups/{name}")]
pub async fn delete_backup_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<String>,
) -> HttpResponse {
    let name = path.into_inner();

    // 只允許刪除 book.dat.bak-*，且不得含路徑分隔字元
    if !name.starts_with(BACKUP_PREFIX)
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
    {
        return ApiError::bad_request("invalid backup file name").error_response();
    }

    let Some(dir) = state.storage.dat_path().parent() else {
        return ApiError::internal_error("storage directory unavailable").error_response();
    };
    let target = dir.join(&name);

    match std::fs::remove_file(&target) {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({ "deleted": true, "name": name })),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            ApiError::not_found("backup file not found").error_response()
        }
        Err(e) => {
            log::error!("delete backup failed: {}", e);
            ApiError::internal_error("failed to delete backup file").error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(storage_stats_handler)
        .service(storage_scan_handler)
        .service(storage_rebuild_handler)
        .service(storage_rebuild_status_handler)
        .service(delete_backup_handler);
}
