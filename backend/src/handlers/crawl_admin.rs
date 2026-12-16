//! 後臺爬蟲管理 API
//!
//! - GET    /api/admin/crawl/sources        列出來源網站
//! - POST   /api/admin/crawl/sources        建立來源網站
//! - PUT    /api/admin/crawl/sources/:id    更新來源網站
//! - DELETE /api/admin/crawl/sources/:id    刪除來源網站
//! - GET    /api/admin/crawl/books          列出書籍爬取配置
//! - POST   /api/admin/crawl/books          建立書籍爬取配置
//! - PUT    /api/admin/crawl/books/:id      更新書籍爬取配置
//! - DELETE /api/admin/crawl/books/:id      刪除書籍爬取配置
//! - POST   /api/admin/crawl/books/:id/run  手動單次爬取
//! - GET    /api/admin/crawl/books/:id/logs 查詢爬取記錄

use actix_web::{error::ResponseError, web, HttpResponse, Responder};
use regex::Regex;
use serde::Deserialize;

use crate::crawler::sidecar::{
    SidecarState, SIDECAR_COOLDOWN_KEY, SIDECAR_ENABLED_KEY, SIDECAR_FAILURE_THRESHOLD_KEY,
    SIDECAR_PROXY_ENABLED_KEY, SIDECAR_PROXY_URL_KEY,
};
use crate::db::models::*;
use crate::db::repository::*;
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::AppState;

type HandlerResult = Result<HttpResponse, ApiError>;

#[derive(Deserialize)]
pub struct ToggleEnabledQuery {
    #[serde(default)]
    pub is_enabled: Option<bool>,
}

#[derive(Deserialize)]
pub struct ListCrawlLogsQuery {
    pub limit: Option<i32>,
    pub offset: Option<i32>,
}

// ============================================================================
// 來源網站 (crawl_sources)
// ============================================================================

/// 列出來源網站
pub async fn list_sources_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    query: web::Query<ToggleEnabledQuery>,
) -> HandlerResult {
    let sources = list_crawl_sources(&state.db, query.is_enabled).await?;
    Ok(HttpResponse::Ok().json(sources))
}

/// 建立來源網站
pub async fn create_source_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<CreateCrawlSourceRequest>,
) -> HandlerResult {
    let source = create_crawl_source(&state.db, &body).await?;
    Ok(HttpResponse::Created().json(source))
}

/// 更新來源網站
pub async fn update_source_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateCrawlSourceRequest>,
) -> HandlerResult {
    let id = path.into_inner();
    let source = update_crawl_source(&state.db, id, &body).await?;
    Ok(HttpResponse::Ok().json(source))
}

/// 刪除來源網站
pub async fn delete_source_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HandlerResult {
    let id = path.into_inner();
    let ok = delete_crawl_source(&state.db, id).await?;
    if ok {
        Ok(HttpResponse::Ok().json(serde_json::json!({ "deleted": true })))
    } else {
        Err(ApiError::not_found("source not found"))
    }
}

// ============================================================================
// 書籍爬取配置 (crawl_books)
// ============================================================================

/// 列出書籍爬取配置
pub async fn list_crawl_books_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    query: web::Query<ToggleEnabledQuery>,
) -> HandlerResult {
    let books = list_crawl_status(&state.db, query.is_enabled).await?;
    Ok(HttpResponse::Ok().json(books))
}

/// 建立書籍爬取配置
pub async fn create_crawl_book_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<CreateCrawlBookRequest>,
) -> HandlerResult {
    // 驗證書籍與來源存在
    let _ = get_book_by_id(&state.db, body.book_id)
        .await?
        .ok_or_else(|| ApiError::not_found("book not found"))?;
    let _ = get_crawl_source_by_id(&state.db, body.source_id)
        .await?
        .ok_or_else(|| ApiError::not_found("source not found"))?;

    // 驗證自訂清洗正則表達式（非空時必須可編譯）
    if let Some(re) = &body.clean_regex {
        if !re.trim().is_empty() {
            Regex::new(re).map_err(|e| ApiError::bad_request(format!("無效的清洗正則表達式: {e}")))?;
        }
    }

    let crawl_book = match create_crawl_book(&state.db, &body).await {
        Ok(cb) => cb,
        Err(e) if e.to_string().contains("UNIQUE") => {
            return Err(ApiError::conflict("此書籍與來源的爬取配置已存在"));
        }
        Err(e) => return Err(ApiError::from(e)),
    };
    Ok(HttpResponse::Created().json(crawl_book))
}

/// 更新書籍爬取配置
pub async fn update_crawl_book_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateCrawlBookRequest>,
) -> HandlerResult {
    let id = path.into_inner();

    // 驗證自訂清洗正則表達式（非空時必須可編譯）
    if let Some(re) = &body.clean_regex {
        if !re.trim().is_empty() {
            Regex::new(re).map_err(|e| ApiError::bad_request(format!("無效的清洗正則表達式: {e}")))?;
        }
    }

    let crawl_book = match update_crawl_book(&state.db, id, &body).await {
        Ok(cb) => cb,
        Err(sqlx::Error::RowNotFound) => {
            return Err(ApiError::not_found("crawl book not found"));
        }
        Err(e) if e.to_string().contains("UNIQUE") => {
            return Err(ApiError::conflict("此書籍與來源的爬取配置已存在"));
        }
        Err(e) => return Err(ApiError::from(e)),
    };
    Ok(HttpResponse::Ok().json(crawl_book))
}

/// 刪除書籍爬取配置
pub async fn delete_crawl_book_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HandlerResult {
    let id = path.into_inner();
    let ok = delete_crawl_book(&state.db, id).await?;
    if ok {
        Ok(HttpResponse::Ok().json(serde_json::json!({ "deleted": true })))
    } else {
        Err(ApiError::not_found("crawl book not found"))
    }
}

/// 手動爬取參數
#[derive(Deserialize, Default)]
pub struct ManualCrawlQuery {
    /// 是否允許覆寫已有正文的章節（預設 false：跳過既有內容）
    #[serde(default)]
    pub overwrite: bool,
    /// 指定從第幾章開始（省略 = 依 crawl_books 設定與既有進度）
    #[serde(default)]
    pub start_chapter_num: Option<u32>,
}

/// 手動單次爬取（兩階段：先抓章節列表 → 再逐章抓取內容）
pub async fn manual_crawl_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    query: web::Query<ManualCrawlQuery>,
) -> HandlerResult {
    let crawl_book_id = path.into_inner();

    // 驗證 crawl_book 存在
    let crawl_book = get_crawl_book_by_id(&state.db, crawl_book_id)
        .await?
        .ok_or_else(|| ApiError::not_found("crawl book not found"))?;

    // 查詢來源
    let source = get_crawl_source_by_id(&state.db, crawl_book.source_id)
        .await?
        .ok_or_else(|| ApiError::not_found("source not found"))?;

    // 階段一：章節列表（來源書籍網址 + 章節列表選擇器）
    let list_url = crawl_book
        .source_book_url
        .clone()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request("此爬取配置未設定來源書籍網址"))?;

    let list_selector = source
        .list_selector
        .clone()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request("此來源未設定章節列表選擇器"))?;

    // 提交 list 任務：Worker 抓到章節清單後會自動為每章建立 chapter 任務
    let task_id = state
        .crawler_manager
        .submit_list_task(
            crawl_book.book_id as u64,
            Some(crawl_book_id),
            list_url,
            list_selector,
            source.content_selector.clone(),
            source.title_selector.clone(),
            source.use_sidecar,
            query.overwrite,
            query.start_chapter_num,
        )
        .await
        .map_err(|e| ApiError::internal_error(format!("failed to submit crawl task: {e}")))?;

    Ok(HttpResponse::Accepted().json(serde_json::json!({
        "message": "crawl task submitted",
        "task_id": task_id,
        "crawl_book_id": crawl_book_id,
        "last_crawled_chapter_num": crawl_book.last_crawled_chapter_num,
        "requested_start_chapter_num": query.start_chapter_num,
        "overwrite": query.overwrite,
    })))
}

/// 提交章節列表爬取任務（可覆寫來源設定）
#[derive(Deserialize)]
pub struct CrawlListRequest {
    /// 本地書籍 ID（未帶 crawl_book_id 時必填）
    pub book_id: Option<i32>,
    /// 書籍爬取配置 ID（crawl_books.id）；帶入時會沿用來源設定並寫入 crawl_logs
    pub crawl_book_id: Option<i32>,
    /// 章節列表 URL（省略 = 使用配置的來源書籍網址）
    pub list_url: Option<String>,
    /// 章節列表 CSS 選擇器（省略 = 使用來源設定）
    pub list_selector: Option<String>,
    /// 章節正文 CSS 選擇器（省略 = 使用來源設定）
    pub content_selector: Option<String>,
    /// 章節標題 CSS 選擇器（省略 = 使用來源設定）
    pub title_selector: Option<String>,
    /// 是否改走 Sidecar 渲染通道（省略 = 使用來源設定）
    pub use_sidecar: Option<bool>,
    /// 是否允許覆寫已有正文的章節（預設 false：跳過既有內容）
    #[serde(default)]
    pub overwrite: bool,
    /// 指定從第幾章開始（省略 = 依爬取配置與既有進度）
    #[serde(default)]
    pub start_chapter_num: Option<u32>,
}

/// 提交「章節列表 → 章節內容」兩階段爬取任務
pub async fn submit_list_crawl_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<CrawlListRequest>,
) -> HandlerResult {
    let non_empty = |value: Option<String>| -> Option<String> {
        value
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };

    // 有帶爬取配置時，沿用來源網站設定（清單網址 / 選擇器 / Sidecar）
    let (mut book_id, mut list_url_default, mut list_selector_default) =
        (body.book_id, None, None);
    let mut content_selector_default: Option<String> = None;
    let mut title_selector_default: Option<String> = None;
    let mut use_sidecar_default = false;

    if let Some(crawl_book_id) = body.crawl_book_id {
        let crawl_book = get_crawl_book_by_id(&state.db, crawl_book_id)
            .await?
            .ok_or_else(|| ApiError::not_found("crawl book not found"))?;

        let source = get_crawl_source_by_id(&state.db, crawl_book.source_id)
            .await?
            .ok_or_else(|| ApiError::not_found("source not found"))?;

        book_id = Some(crawl_book.book_id);
        list_url_default = crawl_book.source_book_url.clone();
        list_selector_default = source.list_selector.clone();
        content_selector_default = Some(source.content_selector.clone());
        title_selector_default = source.title_selector.clone();
        use_sidecar_default = source.use_sidecar;
    }

    let book_id = book_id.ok_or_else(|| ApiError::bad_request("缺少書籍 ID"))?;

    let list_url = non_empty(body.list_url.clone())
        .or_else(|| non_empty(list_url_default))
        .ok_or_else(|| ApiError::bad_request("缺少章節列表 URL"))?;

    let list_selector = non_empty(body.list_selector.clone())
        .or_else(|| non_empty(list_selector_default))
        .ok_or_else(|| ApiError::bad_request("缺少章節列表選擇器"))?;

    let content_selector = non_empty(body.content_selector.clone())
        .or_else(|| non_empty(content_selector_default))
        .ok_or_else(|| ApiError::bad_request("缺少章節正文選擇器"))?;

    let title_selector = non_empty(body.title_selector.clone())
        .or_else(|| non_empty(title_selector_default));

    let task_id = state
        .crawler_manager
        .submit_list_task(
            book_id as u64,
            body.crawl_book_id,
            list_url,
            list_selector,
            content_selector,
            title_selector,
            body.use_sidecar.unwrap_or(use_sidecar_default),
            body.overwrite,
            body.start_chapter_num,
        )
        .await
        .map_err(|e| ApiError::internal_error(format!("failed to submit crawl task: {e}")))?;

    Ok(HttpResponse::Accepted().json(serde_json::json!({
        "message": "crawl list task submitted",
        "task_id": task_id,
        "book_id": book_id,
        "crawl_book_id": body.crawl_book_id,
        "overwrite": body.overwrite,
        "start_chapter_num": body.start_chapter_num,
    })))
}

// ============================================================================
// 爬取記錄 (crawl_logs)
// ============================================================================

/// 查詢指定書籍的爬取記錄（分頁）
pub async fn list_crawl_logs_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    query: web::Query<ListCrawlLogsQuery>,
) -> HandlerResult {
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);
    let logs = list_crawl_logs(&state.db, path.into_inner(), limit, offset).await?;
    Ok(HttpResponse::Ok().json(logs))
}

#[derive(Deserialize)]
pub struct ListAllLogsQuery {
    pub crawl_book_id: Option<i32>,
    pub status: Option<String>,
    pub limit: Option<i32>,
    pub offset: Option<i32>,
}

/// 查詢全部爬取記錄（可依配置/狀態篩選、分頁）
pub async fn list_all_crawl_logs_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    query: web::Query<ListAllLogsQuery>,
) -> HandlerResult {
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0).max(0);
    let status = query
        .status
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all");

    let items =
        list_crawl_logs_filtered(&state.db, query.crawl_book_id, status, limit, offset).await?;
    let total = count_crawl_logs_filtered(&state.db, query.crawl_book_id, status).await?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "items": items,
        "total": total,
        "limit": limit,
        "offset": offset,
    })))
}

#[derive(Deserialize)]
pub struct ClearLogsQuery {
    pub crawl_book_id: Option<i32>,
}

/// 清除爬取記錄（crawl_book_id 省略時清除全部）
pub async fn clear_crawl_logs_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    query: web::Query<ClearLogsQuery>,
) -> HandlerResult {
    let deleted = delete_crawl_logs(&state.db, query.crawl_book_id).await?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "deleted": deleted })))
}

// ============================================================================
// 爬蟲任務狀態 (crawl_tasks)
// ============================================================================

#[derive(Deserialize)]
pub struct ListCrawlTasksQuery {
    pub status: Option<String>,
    pub limit: Option<i32>,
    pub offset: Option<i32>,
}

/// 列出爬蟲任務（可依狀態篩選、分頁）
pub async fn list_crawl_tasks_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    query: web::Query<ListCrawlTasksQuery>,
) -> HandlerResult {
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0).max(0);
    let status = query
        .status
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "all");

    let items = list_crawl_tasks(&state.db, status, limit, offset).await?;
    let total = count_crawl_tasks(&state.db, status).await?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "items": items,
        "total": total,
        "limit": limit,
        "offset": offset,
    })))
}

/// 取得單一爬蟲任務
pub async fn get_crawl_task_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HandlerResult {
    let task = get_crawl_task(&state.db, path.into_inner())
        .await?
        .ok_or_else(|| ApiError::not_found("crawl task not found"))?;
    Ok(HttpResponse::Ok().json(task))
}

/// 清除已完成／失敗的爬蟲任務（保留排隊中／執行中）
pub async fn clear_crawl_tasks_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
) -> HandlerResult {
    let deleted = delete_finished_crawl_tasks(&state.db).await?;
    Ok(HttpResponse::Ok().json(serde_json::json!({ "deleted": deleted })))
}

/// 重試失敗的爬蟲任務：重設為 queued 並重新送入 worker 佇列。
pub async fn retry_crawl_task_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HandlerResult {
    let task_id = path.into_inner();

    let record = get_crawl_task(&state.db, task_id)
        .await?
        .ok_or_else(|| ApiError::not_found("crawl task not found"))?;

    if record.status != "failed" {
        return Err(ApiError::conflict("只有失敗的任務可以重試"));
    }

    let crawl_book = match record.crawl_book_id {
        Some(id) => get_crawl_book_by_id(&state.db, id).await?,
        None => None,
    };
    let source = match crawl_book.as_ref() {
        Some(cb) => get_crawl_source_by_id(&state.db, cb.source_id).await?,
        None => None,
    };

    let (referer, list_selector, list_url, title_selector, chapter_title, overwrite) =
        match record.task_type.as_str() {
            "list" => {
                let list_selector = source
                    .as_ref()
                    .and_then(|s| s.list_selector.clone())
                    .filter(|v| !v.trim().is_empty())
                    .ok_or_else(|| {
                        ApiError::bad_request("此任務缺少章節列表選擇器，無法重試")
                    })?;
                (
                    None,
                    Some(list_selector),
                    Some(record.target_url.clone()),
                    source.as_ref().and_then(|s| s.title_selector.clone()),
                    None,
                    false,
                )
            }
            "chapter" => {
                let chapter_title = get_chapter_by_num(
                    &state.db,
                    record.book_id,
                    record.chapter_index,
                )
                .await?
                .map(|c| c.chapter_title);
                (
                    crawl_book
                        .as_ref()
                        .and_then(|cb| cb.last_crawled_chapter_url.clone())
                        .or_else(|| {
                            crawl_book
                                .as_ref()
                                .and_then(|cb| cb.source_book_url.clone())
                        }),
                    None,
                    crawl_book
                        .as_ref()
                        .and_then(|cb| cb.source_book_url.clone()),
                    source.as_ref().and_then(|s| s.title_selector.clone()),
                    chapter_title,
                    true,
                )
            }
            other => {
                return Err(ApiError::bad_request(format!(
                    "不支援重試的任務類型: {other}"
                )));
            }
        };

    let task = crate::crawler::CrawlTask {
        book_id: record.book_id as u64,
        chapter_index: record.chapter_index as u32,
        target_url: record.target_url.clone(),
        content_selector: record.content_selector.clone(),
        crawl_book_id: record.crawl_book_id,
        use_sidecar: record.use_sidecar,
        referer,
        task_type: record.task_type.clone(),
        list_selector,
        list_url,
        title_selector,
        chapter_title,
        overwrite,
        start_chapter_num: None,
    };

    if !reset_crawl_task_for_retry(&state.db, task_id).await? {
        return Err(ApiError::conflict("只有失敗的任務可以重試"));
    }

    if let Err(e) = state.crawler_manager.requeue(task_id, task).await {
        // 入列失敗時還原為 failed，避免卡在 queued
        let _ = mark_crawl_task_finished(
            &state.db,
            task_id,
            "failed",
            record.via_sidecar,
            Some(e.as_str()),
        )
        .await;
        return Err(ApiError::internal_error(e));
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "retried": true,
        "task_id": task_id,
        "status": "queued",
    })))
}

// ============================================================================
// Sidecar 服務位址設定
// ============================================================================

#[derive(Deserialize)]
pub struct SidecarConfigRequest {
    /// 省略代表不修改；空字串代表回到預設
    pub url: Option<String>,
    pub failure_threshold: Option<u32>,
    pub cooldown_secs: Option<u64>,
}

/// 取得目前外部 Sidecar 位址與熔斷設定
pub async fn get_sidecar_config_handler(
    _user: AuthUser,
    _state: web::Data<AppState>,
) -> HandlerResult {
    let sidecar = SidecarState::global();
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "url": crate::crawler::fetcher::sidecar_base(),
        "default_url": crate::crawler::fetcher::default_sidecar_base(),
        "enabled": sidecar.is_enabled(),
        "failure_threshold": sidecar.failure_threshold(),
        "cooldown_secs": sidecar.cooldown_secs(),
    })))
}

/// 更新外部 Sidecar 位址與熔斷參數（皆為選填）
pub async fn update_sidecar_config_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<SidecarConfigRequest>,
) -> HandlerResult {
    let sidecar = SidecarState::global();

    if let Some(raw_url) = body.url.as_deref() {
        let url = raw_url.trim().to_string();
        if url.is_empty() {
            set_setting(&state.db, crate::crawler::fetcher::SIDECAR_SETTING_KEY, "").await?;
            crate::crawler::fetcher::set_sidecar_base(
                &crate::crawler::fetcher::default_sidecar_base(),
            );
        } else {
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err(ApiError::bad_request(
                    "sidecar url 必須以 http:// 或 https:// 開頭",
                ));
            }
            set_setting(
                &state.db,
                crate::crawler::fetcher::SIDECAR_SETTING_KEY,
                &url,
            )
            .await?;
            crate::crawler::fetcher::set_sidecar_base(&url);
        }
    }

    if let Some(threshold) = body.failure_threshold {
        let threshold = threshold.max(1);
        sidecar.set_failure_threshold(threshold);
        set_setting(
            &state.db,
            SIDECAR_FAILURE_THRESHOLD_KEY,
            &threshold.to_string(),
        )
        .await?;
    }

    if let Some(cooldown_secs) = body.cooldown_secs {
        let cooldown_secs = cooldown_secs.max(1);
        sidecar.set_cooldown_secs(cooldown_secs);
        set_setting(&state.db, SIDECAR_COOLDOWN_KEY, &cooldown_secs.to_string()).await?;
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "url": crate::crawler::fetcher::sidecar_base(),
        "failure_threshold": sidecar.failure_threshold(),
        "cooldown_secs": sidecar.cooldown_secs(),
    })))
}

/// Sidecar 健康狀態（線上/離線、最後響應、連續失敗、熔斷狀態）
pub async fn get_sidecar_health_handler(
    _user: AuthUser,
    _state: web::Data<AppState>,
) -> HandlerResult {
    Ok(HttpResponse::Ok().json(SidecarState::global().snapshot()))
}

#[derive(Deserialize)]
pub struct SidecarCircuitRequest {
    pub enabled: bool,
}

/// 一鍵熔斷開關：手動啟用/停用 Sidecar Slow Path（重新啟用時重置熔斷）
pub async fn update_sidecar_circuit_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<SidecarCircuitRequest>,
) -> HandlerResult {
    let sidecar = SidecarState::global();
    sidecar.set_enabled(body.enabled);

    set_setting(
        &state.db,
        SIDECAR_ENABLED_KEY,
        if body.enabled { "1" } else { "0" },
    )
    .await?;

    Ok(HttpResponse::Ok().json(sidecar.snapshot()))
}

// ============================================================================
// 自動排程器（Scheduler）
// ============================================================================

#[derive(Deserialize)]
pub struct SchedulerToggleRequest {
    pub enabled: bool,
}

/// 取得自動排程器狀態
pub async fn get_scheduler_status_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
) -> HandlerResult {
    Ok(HttpResponse::Ok().json(state.scheduler.status()))
}

/// 開啟/關閉自動排程器
pub async fn update_scheduler_toggle_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<SchedulerToggleRequest>,
) -> HandlerResult {
    state.scheduler.set_enabled(body.enabled);

    set_setting(
        &state.db,
        crate::crawler::scheduler::SCHEDULER_ENABLED_KEY,
        if body.enabled { "1" } else { "0" },
    )
    .await?;

    Ok(HttpResponse::Ok().json(state.scheduler.status()))
}

/// 手動觸發一次排程掃描
pub async fn trigger_scheduler_scan_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
) -> HandlerResult {
    let count = state
        .scheduler
        .trigger_scan()
        .await
        .map_err(|e| ApiError::internal_error(format!("scheduler scan failed: {e}")))?;
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "submitted": count,
    })))
}

// ============================================================================
// 爬取並發數
// ============================================================================

#[derive(Deserialize)]
pub struct ConcurrencyRequest {
    pub concurrency: usize,
}

/// 取得目前爬取並發數
pub async fn get_concurrency_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
) -> HandlerResult {
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "concurrency": state.crawler_manager.concurrency(),
        "min": crate::crawler::MIN_CRAWLER_CONCURRENCY,
        "max": crate::crawler::MAX_CRAWLER_CONCURRENCY,
    })))
}

/// 更新爬取並發數（1–32），並持久化到 settings
pub async fn update_concurrency_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<ConcurrencyRequest>,
) -> HandlerResult {
    let concurrency = body.concurrency;
    if !(crate::crawler::MIN_CRAWLER_CONCURRENCY
        ..=crate::crawler::MAX_CRAWLER_CONCURRENCY)
        .contains(&concurrency)
    {
        return Err(ApiError::bad_request(format!(
            "concurrency must be between {} and {}",
            crate::crawler::MIN_CRAWLER_CONCURRENCY,
            crate::crawler::MAX_CRAWLER_CONCURRENCY
        )));
    }

    state.crawler_manager.set_concurrency(concurrency);
    set_setting(
        &state.db,
        crate::crawler::CRAWLER_CONCURRENCY_KEY,
        &concurrency.to_string(),
    )
    .await?;

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "concurrency": state.crawler_manager.concurrency(),
    })))
}

// ============================================================================
// Sidecar 代理設定
// ============================================================================

#[derive(Deserialize)]
pub struct SidecarProxyConfigRequest {
    /// 代理 URL（空字串或省略 = 直連），格式 http://[user:pass@]host:port
    pub url: Option<String>,
    /// 是否啟用代理（預設 false）
    pub enabled: Option<bool>,
}

/// 取得目前 Sidecar 代理設定（Sidecar 進程內部呼叫，僅綁 127.0.0.1，無需 JWT）
pub async fn get_sidecar_proxy_handler(
    _state: web::Data<AppState>,
) -> HandlerResult {
    let sidecar = SidecarState::global();
    Ok(HttpResponse::Ok().json(serde_json::json!({
        "url": sidecar.proxy_url(),
        "enabled": sidecar.proxy_enabled(),
    })))
}

/// 更新 Sidecar 代理設定（Sidecar 進程內部呼叫，僅綁 127.0.0.1，無需 JWT）
pub async fn update_sidecar_proxy_handler(
    state: web::Data<AppState>,
    body: web::Json<SidecarProxyConfigRequest>,
) -> HandlerResult {
    let sidecar = SidecarState::global();

    if let Some(url) = body.url.as_deref() {
        let trimmed = url.trim();
        sidecar.set_proxy_url(Some(trimmed));
        if trimmed.is_empty() {
            set_setting(&state.db, SIDECAR_PROXY_URL_KEY, "").await?;
        } else {
            set_setting(&state.db, SIDECAR_PROXY_URL_KEY, trimmed).await?;
        }
    }

    if let Some(enabled) = body.enabled {
        sidecar.set_proxy_enabled(enabled);
        set_setting(
            &state.db,
            SIDECAR_PROXY_ENABLED_KEY,
            if enabled { "1" } else { "0" },
        )
        .await?;
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({
        "url": sidecar.proxy_url(),
        "enabled": sidecar.proxy_enabled(),
    })))
}

// ============================================================================
// 路由註冊
// ============================================================================

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/admin/crawl")
            // 提交單章任務（與舊版 /api/crawl 並存）
            .route("", web::post().to(crate::handlers::crawl::crawl_handler))
            // 提交「章節列表 → 章節內容」兩階段任務
            .route("/list", web::post().to(submit_list_crawl_handler))
            // 來源網站
            .service(
                web::resource("/sources")
                    .route(web::get().to(list_sources_handler))
                    .route(web::post().to(create_source_handler)),
            )
            .service(
                web::resource("/sources/{id}")
                    .route(web::put().to(update_source_handler))
                    .route(web::delete().to(delete_source_handler)),
            )
            // 書籍爬取配置
            .service(
                web::resource("/books")
                    .route(web::get().to(list_crawl_books_handler))
                    .route(web::post().to(create_crawl_book_handler)),
            )
            .service(
                web::resource("/books/{id}")
                    .route(web::put().to(update_crawl_book_handler))
                    .route(web::delete().to(delete_crawl_book_handler)),
            )
            .service(web::resource("/books/{id}/run").route(web::post().to(manual_crawl_handler)))
            // 外部 Sidecar 服務位址與熔斷設定
            .service(
                web::resource("/sidecar")
                    .route(web::get().to(get_sidecar_config_handler))
                    .route(web::put().to(update_sidecar_config_handler)),
            )
            .service(
                web::resource("/sidecar/health").route(web::get().to(get_sidecar_health_handler)),
            )
            .service(
                web::resource("/sidecar/circuit")
                    .route(web::put().to(update_sidecar_circuit_handler)),
            )
            .service(
                web::resource("/sidecar/proxy")
                    .route(web::get().to(get_sidecar_proxy_handler))
                    .route(web::put().to(update_sidecar_proxy_handler)),
            )
            // 爬蟲任務狀態（排隊中 / 執行中 / 已完成 / 失敗）
            .service(
                web::resource("/tasks")
                    .route(web::get().to(list_crawl_tasks_handler))
                    .route(web::delete().to(clear_crawl_tasks_handler)),
            )
            .service(web::resource("/tasks/{id}").route(web::get().to(get_crawl_task_handler)))
            .service(
                web::resource("/tasks/{id}/retry")
                    .route(web::post().to(retry_crawl_task_handler)),
            )
            // 自動排程器（Scheduler）
            .service(
                web::resource("/scheduler/status")
                    .route(web::get().to(get_scheduler_status_handler)),
            )
            .service(
                web::resource("/scheduler/toggle")
                    .route(web::put().to(update_scheduler_toggle_handler)),
            )
            .service(
                web::resource("/scheduler/scan")
                    .route(web::post().to(trigger_scheduler_scan_handler)),
            )
            // 爬取並發數
            .service(
                web::resource("/concurrency")
                    .route(web::get().to(get_concurrency_handler))
                    .route(web::put().to(update_concurrency_handler)),
            )
            // 爬取記錄（全部 / 依配置篩選）
            .service(
                web::resource("/logs")
                    .route(web::get().to(list_all_crawl_logs_handler))
                    .route(web::delete().to(clear_crawl_logs_handler)),
            )
            // 單一配置的爬取記錄
            .service(
                web::resource("/books/{id}/logs").route(web::get().to(list_crawl_logs_handler)),
            ),
    );
}
