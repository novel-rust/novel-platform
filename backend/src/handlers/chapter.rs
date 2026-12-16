//! 章節內容 API
//!
//! - API-06: `GET /api/chapters/:book_id/:chapter_id` — 透過 NovelStorage 讀取並回傳章節內容
//! - AM-08: `POST /api/books/:id/chapters` — 新增章節（壓縮內容寫入 .dat 儲存引擎，並寫入 SQLite）
//! - AM-09: `PUT /api/chapters/:book_id/:chapter_id` — 編輯章節內容（追加寫入新內容並更新偏移量）
//!
//! 流程（讀取）：
//! 1. 先查快取（Moka chapter cache，key = "book_id:chapter_num"）
//! 2. 快取未命中時，查 SQLite 取得 content_offset / content_length
//! 3. 透過 NovelStorage 解壓縮讀取章節內容
//! 4. 寫入快取並回傳
//!
//! 流程（寫入）：
//! 1. 驗證書籍存在
//! 2. 使用 zstd 壓縮章節內容，追加寫入 .dat 檔案，取得偏移量與長度
//! 3. 在 SQLite 中插入/更新章節記錄（content_offset、content_length、word_count）
//!
//! 錯誤回傳一律使用 `ApiError`（E-02 統一 `{error, message}` 形狀）。

use actix_multipart::Multipart;
use actix_web::{delete, get, post, put, web, HttpResponse};
use actix_web::error::ResponseError;
use futures_util::StreamExt;
use crate::db::{
    create_chapter_with_visibility_and_stats, delete_chapter, delete_chapters_by_ids,
    get_chapter_by_num, get_book_by_id, rename_volume, resolve_book_by_ident,
    resolve_chapter_by_ident, set_chapters_hidden, update_chapter_with_stats,
    update_chapters_volume_by_ids, volume_exists,
};
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::kv::KvRepos;
use crate::AppState;
use serde::{Deserialize, Serialize};

#[derive(Serialize)]
struct ChapterResponse {
    chapter_id: i32,
    book_id: i32,
    chapter_num: i32,
    chapter_title: String,
    word_count: i64,
    volume_name: String,
    adult_ratio: i64,
    effective_char_count: i64,
    adult_effective_char_count: i64,
    content: String,
}

#[derive(Debug, Deserialize)]
struct CreateChapterRequest {
    chapter_num: Option<i32>,
    chapter_title: String,
    content: String,
    volume_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpdateChapterRequest {
    chapter_num: Option<i32>,
    chapter_title: Option<String>,
    content: Option<String>,
    volume_name: Option<String>,
    /// 是否隱藏（true = 前台不顯示）
    is_hidden: Option<bool>,
}

// ---------------------------------------------------------------------------
// API-06: GET /api/chapters/:book_id/:chapter_id — 透過 NovelStorage 讀取並回傳章節內容
// 接受 book public_id（向下相容舊 id），chapter_id 為章節號
// ---------------------------------------------------------------------------

#[get("/chapters/{book_id}/{chapter_id}")]
async fn get_chapter_handler(
    state: web::Data<AppState>,
    path: web::Path<(i64, i32)>,
) -> HttpResponse {
    let (book_ident, chapter_num) = path.into_inner();
    let cache_key = format!("{}:{}", book_ident, chapter_num);

    // 1. 先查快取
    if let Some(cached) = state.cache.get_chapter(&cache_key).await {
        // 快取中存的是原文 content，直接回傳（仍需組裝完整回應）
        let chapter = match resolve_chapter_by_ident(&state.db, book_ident, chapter_num).await {
            Ok(Some(c)) => c,
            _ => {
                return ApiError::not_found("chapter not found").error_response();
            }
        };
        return HttpResponse::Ok().json(ChapterResponse {
            chapter_id: chapter.id,
            book_id: chapter.book_id,
            chapter_num: chapter.chapter_num,
            chapter_title: chapter.chapter_title.clone(),
            word_count: chapter.word_count,
            volume_name: chapter.volume_name.clone(),
            adult_ratio: chapter.adult_ratio,
            effective_char_count: chapter.effective_char_count,
            adult_effective_char_count: chapter.adult_effective_char_count,
            content: cached,
        });
    }

    // 2. 查 SQLite 取得章節索引
    let chapter = match resolve_chapter_by_ident(&state.db, book_ident, chapter_num).await {
        Ok(Some(c)) => c,
        Ok(None) => {
            return ApiError::not_found("chapter not found").error_response();
        }
        Err(e) => {
            log::error!("get_chapter query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 3. 透過 NovelStorage 解壓縮讀取章節內容
    let content = match state
        .storage
        .read_chapter(
            chapter.content_offset as usize,
            chapter.content_length as usize,
        )
        .await
    {
        Ok(text) => text,
        Err(e) => {
            log::error!("read_chapter failed: {}", e);
            return ApiError::storage_error(e.to_string()).error_response();
        }
    };

    // 4. 寫入快取
    state.cache.set_chapter(&cache_key, content.clone()).await;

    HttpResponse::Ok().json(ChapterResponse {
        chapter_id: chapter.id,
        book_id: chapter.book_id,
        chapter_num: chapter.chapter_num,
        chapter_title: chapter.chapter_title,
        word_count: chapter.word_count,
        volume_name: chapter.volume_name,
        adult_ratio: chapter.adult_ratio,
        effective_char_count: chapter.effective_char_count,
        adult_effective_char_count: chapter.adult_effective_char_count,
        content,
    })
}

// ---------------------------------------------------------------------------
// 輔助端點：GET /api/books/:id/chapters（章節列表，供 API-06 擴充）
// 接受 public_id，向下相容舊 id
// ---------------------------------------------------------------------------

#[get("/books/{book_id}/chapters")]
async fn list_book_chapters_handler(
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let book_ident = path.into_inner();

    // 解析書籍（public_id 或 內部 id）
    let book = match resolve_book_by_ident(&state.db, book_ident).await {
        Ok(Some(b)) => b,
        Ok(None) => {
            return ApiError::not_found("book not found").error_response();
        }
        Err(e) => {
            log::error!("resolve_book failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    let book_id = book.id;

    // 查詢章節列表（元數據，不含全文內容）
    match crate::db::list_chapters_by_book(&state.db, book_id).await {
        Ok(chapters) => HttpResponse::Ok().json(chapters),
        Err(e) => {
            log::error!("list_chapters failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// AM-08: POST /api/books/:id/chapters — 新增章節
// ---------------------------------------------------------------------------

#[post("/books/{book_id}/chapters")]
async fn create_chapter_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i64>,
    body: web::Json<CreateChapterRequest>,
) -> HttpResponse {
    let book_ident = path.into_inner();

    if body.chapter_title.trim().is_empty() {
        return ApiError::bad_request("chapter_title is required").error_response();
    }
    if body.content.trim().is_empty() {
        return ApiError::bad_request("content is required").error_response();
    }

    // 1. 驗證書籍存在（book_id 接受 public_id，向下相容舊 id）
    let book = match resolve_book_by_ident(&state.db, book_ident).await {
        Ok(Some(b)) => b,
        Ok(None) => {
            return ApiError::not_found("book not found").error_response();
        }
        Err(e) => {
            log::error!("resolve_book failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    let book_id = book.id;

    // 2. 章節號：若提供則驗證；若未提供則自動為最大章節號 + 1
    let chapter_num = match body.chapter_num {
        Some(n) => {
            if n <= 0 {
                return ApiError::bad_request("chapter_num must be positive").error_response();
            }
            n
        }
        None => {
            match crate::db::list_chapters_by_book(&state.db, book_id).await {
                Ok(chapters) => chapters.iter().map(|c| c.chapter_num).max().unwrap_or(0) + 1,
                Err(e) => {
                    log::error!("list_chapters_by_book failed: {}", e);
                    return ApiError::from(e).error_response();
                }
            }
        }
    };

    // 2.5 章節號已存在 → 直接回 409，不寫檔（避免 UNIQUE 失敗後留下孤兒資料塊）
    match crate::db::get_chapter_by_num(&state.db, book_id, chapter_num).await {
        Ok(Some(_)) => {
            return ApiError::conflict(format!(
                "chapter number {chapter_num} already exists for this book"
            ))
            .error_response();
        }
        Ok(None) => {}
        Err(e) => {
            log::error!("get_chapter_by_num failed: {}", e);
            return ApiError::from(e).error_response();
        }
    }

    // 3. 使用 NovelStorage 壓縮並寫入 .dat 檔案（內容 hash 去重）
    let outcome = match state.storage.append_chapter_dedup(&body.content).await {
        Ok(v) => v,
        Err(e) => {
            log::error!("append_chapter failed: {}", e);
            return ApiError::storage_error(e.to_string()).error_response();
        }
    };
    let (content_offset, content_length) = (outcome.offset, outcome.length);

    let word_count = body.content.chars().count() as i64;
    let adult_stats = crate::content_auditor::analyze(&body.content);

    // 4. 在 SQLite 中插入章節記錄
    match create_chapter_with_visibility_and_stats(
        &state.db,
        book_id,
        chapter_num,
        body.chapter_title.trim(),
        content_offset,
        content_length,
        word_count,
        body.volume_name.as_deref().unwrap_or("").trim(),
        false,
        adult_stats,
    )
    .await
    {
        Ok(chapter) => {
            // 清除相關快取（如果有）
            let cache_key = format!("{}:{}", book_ident, chapter_num);
            state.cache.remove_chapter(&cache_key).await;
            state.cache.invalidate_public_book_caches().await;

            HttpResponse::Created().json(chapter)
        }
        Err(e) => {
            log::error!("create_chapter failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// AM-09: PUT /api/chapters/:book_id/:chapter_id — 編輯章節內容
// ---------------------------------------------------------------------------

#[put("/chapters/{book_id}/{chapter_id}")]
async fn update_chapter_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<(i64, i32)>,
    body: web::Json<UpdateChapterRequest>,
) -> HttpResponse {
    let (book_ident, chapter_num) = path.into_inner();
    let cache_key = format!("{}:{}", book_ident, chapter_num);

    // 1. 查詢現有章節（book_id 接受 public_id，向下相容舊 id）
    let existing = match resolve_chapter_by_ident(&state.db, book_ident, chapter_num).await {
        Ok(Some(c)) => c,
        Ok(None) => {
            return ApiError::not_found("chapter not found").error_response();
        }
        Err(e) => {
            log::error!("get_chapter query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 2. 處理章節號變更（若提供了新的章節號）
    let final_chapter_num = if let Some(new_num) = body.chapter_num {
        if new_num != chapter_num {
            // 檢查新章節號是否已被同書籍的其他章節佔用
            let conflict = match crate::db::get_chapter_by_num(
                &state.db,
                existing.book_id,
                new_num,
            ).await {
                Ok(Some(c)) => c.id != existing.id,
                Ok(None) => false,
                Err(e) => {
                    log::error!("check chapter_num conflict failed: {}", e);
                    return ApiError::from(e).error_response();
                }
            };
            if conflict {
                return ApiError::conflict(format!("chapter number {new_num} already exists for this book")).error_response();
            }
        }
        new_num
    } else {
        chapter_num
    };

    // 3. 使用 NovelStorage 壓縮並寫入 .dat 檔案（內容 hash 去重）
    //    必須在所有驗證通過後才寫檔，避免「先寫檔再失敗」留下孤兒資料。
    let (content_offset, content_length) = if let Some(ref content) = body.content {
        match state.storage.append_chapter_dedup(content).await {
            Ok(outcome) => (Some(outcome.offset), Some(outcome.length)),
            Err(e) => {
                log::error!("append_chapter failed: {}", e);
                return ApiError::storage_error(e.to_string()).error_response();
            }
        }
    } else {
        (None, None)
    };
    let word_count = body
        .content
        .as_ref()
        .map(|content| content.chars().count() as i64);
    let adult_stats = body
        .content
        .as_ref()
        .map(|content| crate::content_auditor::analyze(content));

    // 4. 更新 SQLite 章節記錄
    match update_chapter_with_stats(
        &state.db,
        existing.id,
        final_chapter_num,
        body.chapter_title.as_deref().map(|t| t.trim()),
        content_offset,
        content_length,
        word_count,
        body.volume_name.as_deref().map(|t| t.trim()),
        body.is_hidden,
        adult_stats,
    )
    .await
    {
        Ok(chapter) => {
            // 清除相關快取（舊章節號 + 新章節號）
            state.cache.remove_chapter(&cache_key).await;
            if final_chapter_num != chapter_num {
                let new_cache_key = format!("{}:{}", book_ident, final_chapter_num);
                state.cache.remove_chapter(&new_cache_key).await;
            }
            // 章節異動後，清除書籍列表、目錄與書籍詳情快取
            state.cache.invalidate_public_book_caches().await;

            HttpResponse::Ok().json(chapter)
        }
        Err(e) => {
            log::error!("update_chapter failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// AM-10: DELETE /api/chapters/{book_id}/{chapter_id} — 刪除章節
// ---------------------------------------------------------------------------

#[delete("/chapters/{book_id}/{chapter_id}")]
async fn delete_chapter_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<(i64, i32)>,
) -> HttpResponse {
    let (book_ident, chapter_num) = path.into_inner();
    let cache_key = format!("{}:{}", book_ident, chapter_num);

    // 1. 查詢現有章節（book_id 接受 public_id，向下相容舊 id）
    let existing = match resolve_chapter_by_ident(&state.db, book_ident, chapter_num).await {
        Ok(Some(c)) => c,
        Ok(None) => {
            return ApiError::not_found("chapter not found").error_response();
        }
        Err(e) => {
            log::error!("get_chapter query failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 2. 刪除 SQLite 章節索引記錄
    match delete_chapter(&state.db, existing.book_id, chapter_num).await {
        Ok(true) => {
            // 3. 清除相關快取（避免舊內容與書籍統計殘留）
            state.cache.remove_chapter(&cache_key).await;
            state.cache.invalidate_public_book_caches().await;

            HttpResponse::Ok().json(serde_json::json!({
                "deleted": true,
                "book_id": existing.book_id,
                "chapter_num": existing.chapter_num,
                "chapter_id": existing.id,
            }))
        }
        Ok(false) => ApiError::not_found("chapter not found").error_response(),
        Err(e) => {
            log::error!("delete_chapter failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// POST /api/chapters/import — 導入 md 格式章節內容（受保護）
// ---------------------------------------------------------------------------

#[post("/chapters/import")]
async fn import_chapter_handler(
    _user: AuthUser,
    mut payload: Multipart,
) -> HttpResponse {
    let mut file_content: Option<Vec<u8>> = None;

    while let Some(item) = payload.next().await {
        let mut field = match item {
            Ok(f) => f,
            Err(e) => {
                log::error!("multipart field failed: {}", e);
                return ApiError::bad_request("invalid multipart payload").error_response();
            }
        };
        let field_name = field.name().map(|n| n.to_string()).unwrap_or_default();
        if field_name == "file" {
            let mut content: Vec<u8> = Vec::new();
            while let Some(chunk) = field.next().await {
                match chunk {
                    Ok(bytes) => content.extend_from_slice(&bytes),
                    Err(_) => {
                        return ApiError::bad_request("failed to read file").error_response()
                    }
                }
            }
            file_content = Some(content);
        } else {
            let _ = field.next().await;
        }
    }

    let file_content = match file_content {
        Some(c) if !c.is_empty() => c,
        _ => return ApiError::bad_request("file is required").error_response(),
    };

    // 解析 md 內容：第一行以 ## / # 開頭為章節標題，其餘為內容
    let md_text = String::from_utf8_lossy(&file_content);
    let lines: Vec<&str> = md_text.lines().collect();
    let (chapter_title, chapter_content) = if let Some(first_line) = lines.first() {
        let trimmed = first_line.trim();
        let title = trimmed
            .strip_prefix("## ")
            .or_else(|| trimmed.strip_prefix("# "))
            .unwrap_or(trimmed)
            .trim()
            .to_string();
        (title, lines[1..].join("\n").trim().to_string())
    } else {
        return ApiError::bad_request("empty file").error_response();
    };

    if chapter_title.is_empty() {
        return ApiError::bad_request("chapter title is empty in md file").error_response();
    }
    if chapter_content.is_empty() {
        return ApiError::bad_request("chapter content is empty in md file").error_response();
    }

    // 僅回傳解析結果，不建立章節（由前端填入表單，使用者按保存才建立）
    HttpResponse::Ok().json(serde_json::json!({
        "chapter_title": chapter_title,
        "content": chapter_content,
    }))
}

// ---------------------------------------------------------------------------
// POST /api/chapters/import-batch — 批量導入 md 章節內容（受保護）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ImportBatchForm {
    book_id: String,
    volume_name: Option<String>,
}

#[post("/chapters/import-batch")]
async fn import_batch_chapter_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    mut payload: Multipart,
) -> HttpResponse {
    let mut book_id: Option<String> = None;
    let mut volume_name: Option<String> = None;
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();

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
            "book_id" => {
                let mut text = String::new();
                while let Some(chunk) = field.next().await {
                    match chunk {
                        Ok(bytes) => text.push_str(&String::from_utf8_lossy(&bytes)),
                        Err(_) => {
                            return ApiError::bad_request("failed to read book_id").error_response()
                        }
                    }
                }
                book_id = Some(text);
            }
            "volume_name" => {
                let mut text = String::new();
                while let Some(chunk) = field.next().await {
                    match chunk {
                        Ok(bytes) => text.push_str(&String::from_utf8_lossy(&bytes)),
                        Err(_) => {
                            return ApiError::bad_request("failed to read volume_name").error_response()
                        }
                    }
                }
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    volume_name = Some(trimmed.to_string());
                }
            }
            "files" => {
                let filename = field
                    .content_disposition()
                    .and_then(|cd| cd.get_filename().map(|f| f.to_string()))
                    .unwrap_or("unknown.md".to_string());
                let mut content: Vec<u8> = Vec::new();
                while let Some(chunk) = field.next().await {
                    match chunk {
                        Ok(bytes) => content.extend_from_slice(&bytes),
                        Err(_) => {
                            return ApiError::bad_request("failed to read file").error_response()
                        }
                    }
                }
                files.push((filename, content));
            }
            _ => {
                let _ = field.next().await;
            }
        }
    }

    let book_id = match book_id {
        Some(b) if !b.trim().is_empty() => b,
        _ => return ApiError::bad_request("book_id is required").error_response(),
    };
    if files.is_empty() {
        return ApiError::bad_request("at least one file is required").error_response();
    }

    let book_ident: i64 = match book_id.parse() {
        Ok(v) => v,
        Err(_) => return ApiError::bad_request("invalid book_id").error_response(),
    };
    let book = match resolve_book_by_ident(&state.db, book_ident).await {
        Ok(Some(b)) => b,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => return ApiError::from(e).error_response(),
    };
    let book_id_int = book.id;

    // 取得目前最大章節號
    let existing = match crate::db::list_chapters_by_book(&state.db, book_id_int).await {
        Ok(cs) => cs,
        Err(e) => return ApiError::from(e).error_response(),
    };
    let mut next_chapter_num = existing.iter().map(|c| c.chapter_num).max().unwrap_or(0) + 1;

    let volume_name_str = volume_name.as_deref().unwrap_or("").trim();

    let mut imported = 0usize;
    let mut results: Vec<serde_json::Value> = Vec::new();

    for (filename, content) in &files {
        let md_text = String::from_utf8_lossy(content);
        let lines: Vec<&str> = md_text.lines().collect();
        let (chapter_title, chapter_content) = if let Some(first_line) = lines.first() {
            let trimmed = first_line.trim();
            let title = trimmed
                .strip_prefix("## ")
                .or_else(|| trimmed.strip_prefix("# "))
                .unwrap_or(trimmed)
                .trim()
                .to_string();
            (title, lines[1..].join("\n").trim().to_string())
        } else {
            (String::new(), String::new())
        };

        if chapter_title.is_empty() {
            results.push(serde_json::json!({
                "file": filename,
                "status": "error",
                "error": "chapter title is empty",
            }));
            continue;
        }
        if chapter_content.is_empty() {
            results.push(serde_json::json!({
                "file": filename,
                "status": "error",
                "error": "chapter content is empty",
            }));
            continue;
        }

        match state.storage.append_chapter_dedup(&chapter_content).await {
            Ok(outcome) => {
                let (content_offset, content_length) = (outcome.offset, outcome.length);
                let word_count = chapter_content.chars().count() as i64;
                let adult_stats = crate::content_auditor::analyze(&chapter_content);
                match create_chapter_with_visibility_and_stats(
                    &state.db,
                    book_id_int,
                    next_chapter_num,
                    &chapter_title,
                    content_offset,
                    content_length,
                    word_count,
                    volume_name_str,
                    false,
                    adult_stats,
                ).await {
                    Ok(chapter) => {
                        let cache_key = format!("{}:{}", book_id_int, next_chapter_num);
                        state.cache.remove_chapter(&cache_key).await;
                        imported += 1;
                        next_chapter_num += 1;
                        results.push(serde_json::json!({
                            "file": filename,
                            "status": "imported",
                            "chapter_id": chapter.id,
                            "chapter_num": chapter.chapter_num,
                            "chapter_title": chapter.chapter_title,
                        }));
                    }
                    Err(e) => {
                        log::error!("import batch chapter failed: {}", e);
                        results.push(serde_json::json!({
                            "file": filename,
                            "status": "error",
                            "error": e.to_string(),
                        }));
                    }
                }
            }
            Err(e) => {
                log::error!("append_chapter failed: {}", e);
                results.push(serde_json::json!({
                    "file": filename,
                    "status": "error",
                    "error": e.to_string(),
                }));
            }
        }
    }

    // 寫入 KV latest_updates 表（若有導入成功）
    if imported > 0 {
        state.cache.invalidate_public_book_caches().await;
        let repos = KvRepos::new(&state.redb);
        let last_title = results.iter().rev().find(|r| r.get("status").and_then(|s| s.as_str()) == Some("imported"))
            .and_then(|r| r.get("chapter_title").and_then(|t| t.as_str()))
            .unwrap_or("");
        if !last_title.is_empty() {
            let _ = repos.latest_updates.set_latest_update(&book_id_int.to_string(), last_title);
        }
    }

    HttpResponse::Ok().json(serde_json::json!({
        "imported": imported,
        "total": files.len(),
        "results": results,
    }))
}

// ---------------------------------------------------------------------------
// POST /api/chapters/batch — 批量隱藏／顯示／刪除章節
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct BatchChaptersRequest {
    ids: Vec<i32>,
    action: String,
}

#[post("/chapters/batch")]
async fn batch_chapters_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<BatchChaptersRequest>,
) -> HttpResponse {
    if body.ids.is_empty() {
        return ApiError::bad_request("ids is required").error_response();
    }

    let action = body.action.trim().to_ascii_lowercase();
    match action.as_str() {
        "hide" | "show" => {
            let is_hidden = action == "hide";
            match set_chapters_hidden(&state.db, &body.ids, is_hidden).await {
                Ok(affected) => {
                    state.cache.invalidate_public_book_caches().await;
                    HttpResponse::Ok().json(serde_json::json!({
                        "affected": affected,
                        "action": action,
                    }))
                }
                Err(e) => {
                    log::error!("batch set_chapters_hidden failed: {}", e);
                    ApiError::from(e).error_response()
                }
            }
        }
        "delete" => match delete_chapters_by_ids(&state.db, &body.ids).await {
            Ok(affected) => {
                state.cache.invalidate_public_book_caches().await;
                HttpResponse::Ok().json(serde_json::json!({
                    "affected": affected,
                    "action": action,
                }))
            }
            Err(e) => {
                log::error!("batch delete_chapters_by_ids failed: {}", e);
                ApiError::from(e).error_response()
            }
        },
        _ => ApiError::bad_request("action must be 'hide', 'show' or 'delete'").error_response(),
    }
}

// ---------------------------------------------------------------------------
// POST /api/chapters/batch/move-volume — 批量遷移章節卷名
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct BatchMoveVolumeRequest {
    ids: Vec<i32>,
    volume_name: String,
}

#[post("/chapters/batch/move-volume")]
async fn batch_move_volume_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<BatchMoveVolumeRequest>,
) -> HttpResponse {
    if body.ids.is_empty() {
        return ApiError::bad_request("ids is required").error_response();
    }

    let volume_name = body.volume_name.trim();

    match update_chapters_volume_by_ids(&state.db, &body.ids, volume_name).await {
        Ok(affected) => {
            state.cache.invalidate_public_book_caches().await;
            HttpResponse::Ok().json(serde_json::json!({
                "affected": affected,
                "action": "move-volume",
                "volume_name": volume_name,
            }))
        }
        Err(e) => {
            log::error!("batch move volume failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/books/{book_id}/volumes — 整卷重新命名
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RenameVolumeRequest {
    old_name: String,
    new_name: String,
}

#[put("/books/{book_id}/volumes")]
async fn rename_volume_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i64>,
    body: web::Json<RenameVolumeRequest>,
) -> HttpResponse {
    let book_ident = path.into_inner();
    let old_name = body.old_name.trim();
    let new_name = body.new_name.trim();

    if old_name.is_empty() {
        return ApiError::bad_request("old_name is required").error_response();
    }
    if new_name.is_empty() {
        return ApiError::bad_request("new_name is required").error_response();
    }
    if old_name == new_name {
        return ApiError::bad_request("new_name must differ from old_name").error_response();
    }

    let book = match resolve_book_by_ident(&state.db, book_ident).await {
        Ok(Some(book)) => book,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("rename_volume resolve book failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    match volume_exists(&state.db, book.id, old_name).await {
        Ok(false) => return ApiError::not_found("volume not found").error_response(),
        Err(e) => {
            log::error!("rename_volume check old volume failed: {}", e);
            return ApiError::from(e).error_response();
        }
        Ok(true) => {}
    }

    match volume_exists(&state.db, book.id, new_name).await {
        Ok(true) => {
            return ApiError::conflict("volume name already exists").error_response();
        }
        Err(e) => {
            log::error!("rename_volume check new volume failed: {}", e);
            return ApiError::from(e).error_response();
        }
        Ok(false) => {}
    }

    match rename_volume(&state.db, book.id, old_name, new_name).await {
        Ok(renamed) => {
            // 目錄與書籍詳情快取需要立即失效
            state.cache.invalidate_public_chapter_caches().await;
            HttpResponse::Ok().json(serde_json::json!({
                "renamed": renamed,
                "old_name": old_name,
                "new_name": new_name,
            }))
        }
        Err(e) => {
            log::error!("rename_volume failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(get_chapter_handler)
        .service(list_book_chapters_handler)
        .service(create_chapter_handler)
        .service(update_chapter_handler)
        .service(delete_chapter_handler)
        .service(import_chapter_handler)
        .service(import_batch_chapter_handler)
        .service(batch_chapters_handler)
        .service(batch_move_volume_handler)
        .service(rename_volume_handler);
}
