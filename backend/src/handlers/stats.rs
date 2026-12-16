//! 統計 API（D-02）
//!
//! - `GET /api/stats` — 儀表板統計（受保護，需 JWT，見 B-01）
//!
//! 錯誤回傳一律使用 `ApiError`（E-02 統一 `{error, message}` 形狀）。

use actix_web::{get, post, web, HttpResponse};
use actix_web::error::ResponseError;
use serde::Serialize;
use std::fs;
use std::path::Path;

use crate::db::{count_books, count_chapters, count_users};
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::AppState;

#[derive(Debug, Serialize)]
struct StatsResponse {
    books: i64,
    chapters: i64,
    users: i64,
    // 儲存空間（位元組）
    sqlite_size: i64,
    redb_size: i64,
    moka_memory: i64,
    zstd_size: i64,
    // 進程記憶體（位元組）
    memory_rss: i64,
}

/// 遞迴計算目錄總大小（位元組）；若為單一檔案則回傳該檔案大小；不存在則回傳 0。
fn dir_size(path: &Path) -> i64 {
    if !path.exists() {
        return 0;
    }
    if path.is_file() {
        return path.metadata().map(|m| m.len() as i64).unwrap_or(0);
    }
    let mut total = 0i64;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                total += dir_size(&p);
            } else if let Ok(m) = p.metadata() {
                total += m.len() as i64;
            }
        }
    }
    total
}

/// 讀取進程 RSS 記憶體（位元組）。優先讀取 /proc/self/status (Linux)；
/// 若無法讀取則回傳 0。
fn process_rss() -> i64 {
    if let Ok(contents) = fs::read_to_string("/proc/self/status") {
        for line in contents.lines() {
            if line.starts_with("VmRSS:") {
                // 格式："VmRSS:    12345 kB"
                let rest = line.strip_prefix("VmRSS:").unwrap_or("").trim();
                let kb: i64 = rest
                    .split_whitespace()
                    .next()
                    .unwrap_or("0")
                    .parse::<i64>()
                    .unwrap_or(0);
                return kb * 1024;
            }
        }
    }
    0
}

/// 估算 Moka 快取記憶體（位元組）：所有 cache 的 key + value UTF-8 位元組總和。
/// 這是估算值（不含 Moka 內部開銷），僅供參考。
/// 估算 Moka 快取記憶體（位元組）：所有 cache 的 key + value UTF-8 位元組總和。
/// 這是估算值（不含 Moka 內部開銷），僅供參考。
fn estimate_moka_memory(state: &AppState) -> i64 {
    state.cache.estimate_memory()
}

// ---------------------------------------------------------------------------
// D-02: GET /api/stats（受保護）
// ---------------------------------------------------------------------------

#[get("/stats")]
async fn get_stats_handler(_user: AuthUser, state: web::Data<AppState>) -> HttpResponse {
    let books = match count_books(&state.db).await {
        Ok(v) => v,
        Err(e) => {
            log::error!("count_books failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    let chapters = match count_chapters(&state.db).await {
        Ok(v) => v,
        Err(e) => {
            log::error!("count_chapters failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    let users = match count_users(&state.db).await {
        Ok(v) => v,
        Err(e) => {
            log::error!("count_users failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let sqlite_size = dir_size(Path::new("data/novel.db"));
    let redb_size = dir_size(Path::new("data/redb_db"));
    let moka_memory = estimate_moka_memory(&state);
    let zstd_size = dir_size(Path::new("data/novel_storage/book.dat"))
        + dir_size(Path::new("data/novel_storage/book.idx"));
    let memory_rss = process_rss();

    HttpResponse::Ok().json(StatsResponse {
        books,
        chapters,
        users,
        sqlite_size,
        redb_size,
        moka_memory,
        zstd_size,
        memory_rss,
    })
}

// ---------------------------------------------------------------------------
// 統計資料與閱讀進度 Scheduler 管理
// ---------------------------------------------------------------------------

/// Unix 秒 → ISO 8601（UTC）。
fn unix_to_iso(ts: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp(ts, 0)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_default()
}

/// `GET /api/stats/scheduler` — 檢視待提交數據與下次提交時間（admin）。
#[get("/stats/scheduler")]
async fn get_scheduler_status(_user: AuthUser, state: web::Data<AppState>) -> HttpResponse {
    let interval = crate::stats::FLUSH_INTERVAL_SECS;
    let last_flush_at = state.stats.last_flush_at();
    let next_flush_at = last_flush_at + interval as i64;

    let mut pending_stats: Vec<serde_json::Value> = state
        .stats
        .snapshot_stats()
        .into_iter()
        .filter_map(|(book_id, d)| {
            let id = book_id.parse::<i32>().ok()?;
            Some(serde_json::json!({
                "bookId": id,
                "views": d.views,
                "favs": d.favs,
                "votes": d.votes,
            }))
        })
        .collect();
    pending_stats.sort_by_key(|v| v["bookId"].as_i64().unwrap_or(0));

    let mut pending_progress: Vec<serde_json::Value> = state
        .stats
        .snapshot_progress()
        .into_iter()
        .map(|((user_id, book_id), p)| {
            serde_json::json!({
                "userId": user_id,
                "bookId": book_id,
                "chapterNum": p.chapter_num,
                "progress": p.progress,
            })
        })
        .collect();
    pending_progress.sort_by_key(|v| {
        (
            v["userId"].as_i64().unwrap_or(0),
            v["bookId"].as_i64().unwrap_or(0),
        )
    });

    HttpResponse::Ok().json(serde_json::json!({
        "flushIntervalSecs": interval,
        "lastFlushAt": unix_to_iso(last_flush_at),
        "nextFlushAt": unix_to_iso(next_flush_at),
        "pendingStatsOps": state.stats.pending_stats_ops(),
        "pendingStatsCount": pending_stats.len(),
        "pendingStats": pending_stats,
        "pendingProgressOps": state.stats.pending_progress_ops(),
        "pendingProgressCount": pending_progress.len(),
        "pendingProgress": pending_progress,
    }))
}

/// `POST /api/stats/scheduler/flush` — 手動批量提交（admin）。
#[post("/stats/scheduler/flush")]
async fn flush_scheduler_handler(_user: AuthUser, state: web::Data<AppState>) -> HttpResponse {
    match state.stats.flush_now(&state.db).await {
        Ok((flushed_stats, flushed_progress)) => {
            HttpResponse::Ok().json(serde_json::json!({
                "ok": true,
                "flushedStats": flushed_stats,
                "flushedProgress": flushed_progress,
            }))
        }
        Err(e) => {
            log::error!("manual scheduler flush failed: {e}");
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(get_stats_handler)
        .service(get_scheduler_status)
        .service(flush_scheduler_handler);
}
