//! 書籍 API
//!
//! - API-04: `GET /api/books` — 書籍列表（支援分類過濾與分頁）
//! - API-05: `GET /api/books/:id` — 書籍詳情
//! - AM-03: `POST /api/books` — 新增書籍（寫入 SQLite）
//! - AM-04: `PUT /api/books/:id` — 編輯書籍（更新 SQLite）
//! - AM-05: `DELETE /api/books/:id` — 刪除書籍（從 SQLite 刪除）
//! - `POST /api/books/import` — 從 Markdown 導入書名／作者／簡介（回填表單用）
//!
//! 錯誤回傳一律使用 `ApiError`（E-02 統一 `{error, message}` 形狀）。

use actix_web::{delete, get, post, put, web, HttpRequest, HttpResponse};
use actix_web::error::ResponseError;
use actix_multipart::Multipart;
use futures_util::StreamExt;
use crate::db::{
    create_book, list_books, update_book, delete_book_cascade, resolve_book_by_ident,
    get_book_by_id, list_chapters_by_book, recalc_book_word_count,
    update_chapter_adult_stats, increment_book_recommend_count, increment_book_view_count,
};
use crate::cache::{books_list_key, curated_key, rankings_key};
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::kv::KvRepos;
use crate::stats::{identify_client, visitor_cookie};
use crate::AppState;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct ListBooksQuery {
    limit: Option<i32>,
    offset: Option<i32>,
}

#[derive(Debug, Deserialize)]
struct CreateBookRequest {
    title: String,
    author: String,
    cover: Option<String>,
    description: Option<String>,
    status: String,
    /// 是否為 18+ 內容（預設 false）
    #[serde(default)]
    is_adult: Option<bool>,
}

/// C-03：書籍異動後失效熱門書快取（Moka 全部）與排行榜快取（Moka 已含、Redb 按已知類型）
pub(crate) async fn invalidate_book_caches(state: &AppState) {
    state.cache.invalidate_public_book_caches().await;
    let repos = KvRepos::new(&state.redb);
    for rank_type in ["weekly", "daily", "monthly"] {
        let _ = repos.rankings.remove_rank(&rankings_key(rank_type));
    }
    // 首頁精選榜單（curated:*）同時寫入 Redb KV，必須一併清除，
    // 否則切換 18+ 旗標／封面後，首頁仍會從 KV 讀到舊資料。
    for list_type in ["strongly", "new", "classic"] {
        let _ = repos.hot_cache.remove_hot_cache(&curated_key(list_type));
    }
}

/// 統計數字（點擊／收藏／推薦）變動後失效相關快取。
///
/// 除了列表與排行榜，詳情頁快取（`bookinfo:{public_id}`）
/// 也含有計數，必須一併移除，否則前台會持續顯示舊數字。
pub(crate) async fn invalidate_book_stats_caches(state: &AppState, public_id: Option<i64>) {
    invalidate_book_caches(state).await;
    if let Some(pid) = public_id {
        state.cache.remove_details(&format!("bookinfo:{pid}")).await;
    }
}

#[derive(Debug, Deserialize)]
struct UpdateBookRequest {
    title: Option<String>,
    author: Option<String>,
    cover: Option<String>,
    description: Option<String>,
    status: Option<String>,
    /// 是否隱藏（true = 前台不顯示）
    is_hidden: Option<bool>,
    /// 是否為 18+ 內容（true = 前台封面需遮罩）
    is_adult: Option<bool>,
    /// 是否標記為經典（前台「緋色經典」）
    is_classic: Option<bool>,
}

// ---------------------------------------------------------------------------
// API-04: GET /api/books
// ---------------------------------------------------------------------------

#[get("/books")]
async fn list_books_handler(
    state: web::Data<AppState>,
    query: web::Query<ListBooksQuery>,
) -> HttpResponse {
    let limit = query.limit.unwrap_or(20).clamp(1, 100);
    let offset = query.offset.unwrap_or(0).max(0);

    // C-02：先查 Moka 熱門書快取（命中不查 SQLite）
    let cache_key = books_list_key(None, limit, offset);
    if let Some(cached) = state.cache.get_hot_books(&cache_key).await {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&cached) {
            return HttpResponse::Ok().json(value);
        }
        // 解析失敗視為未命中，繼續查 DB
    }

    match list_books(&state.db, limit, offset).await {
        Ok(books) => {
            // C-03：未命中查 DB 後回填 Moka 快取（TTL 30 分鐘）
            let json_str = serde_json::to_string(&books).unwrap_or_default();
            state.cache.set_hot_books(&cache_key, json_str).await;
            HttpResponse::Ok().json(books)
        }
        Err(e) => {
            log::error!("list_books failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// API-05: GET /api/books/:id — 書籍詳情（接受 public_id，向下相容舊 id）
// ---------------------------------------------------------------------------

#[get("/books/{id}")]
async fn get_book_handler(
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let ident = path.into_inner();
    let book = match resolve_book_by_ident(&state.db, ident).await {
        Ok(Some(book)) => book,
        Ok(None) => {
            return ApiError::not_found("book not found").error_response();
        }
        Err(e) => {
            log::error!("get_book failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    HttpResponse::Ok().json(book)
}

// ---------------------------------------------------------------------------
// AM-03: POST /api/books — 新增書籍
// ---------------------------------------------------------------------------

#[post("/books")]
async fn create_book_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<CreateBookRequest>,
) -> HttpResponse {
    if body.title.trim().is_empty() {
        return ApiError::bad_request("title is required").error_response();
    }
    if body.author.trim().is_empty() {
        return ApiError::bad_request("author is required").error_response();
    }
    if body.status != "ongoing" && body.status != "completed" {
        return ApiError::bad_request("status must be 'ongoing' or 'completed'").error_response();
    }

    match create_book(
        &state.db,
        body.title.trim(),
        body.author.trim(),
        body.cover.as_deref(),
        body.description.as_deref(),
        &body.status,
        body.is_adult.unwrap_or(false),
    )
    .await
    {
        Ok(book) => {
            invalidate_book_caches(&state).await;

            // 寫入 KV latest_updates 表，記錄書籍最新更新
            let repos = KvRepos::new(&state.redb);
            if let Err(e) = repos.latest_updates.set_latest_update(
                &book.id.to_string(),
                &book.title,
            ) {
                log::error!("set_latest_update failed: {}", e);
            }

            HttpResponse::Created().json(book)
        }
        Err(e) => {
            log::error!("create_book failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// AM-04: PUT /api/books/:id — 編輯書籍（接受 public_id，向下相容舊 id）
// ---------------------------------------------------------------------------

#[put("/books/{id}")]
async fn update_book_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i64>,
    body: web::Json<UpdateBookRequest>,
) -> HttpResponse {
    let ident = path.into_inner();
    let book = match resolve_book_by_ident(&state.db, ident).await {
        Ok(Some(book)) => book,
        Ok(None) => {
            return ApiError::not_found("book not found").error_response();
        }
        Err(e) => {
            log::error!("update_book resolve failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    match update_book(
        &state.db,
        book.id,
        body.title.as_deref(),
        body.author.as_deref(),
        body.cover.as_deref(),
        body.description.as_deref(),
        body.status.as_ref().map(|s| s.as_str()),
        body.is_hidden,
        body.is_adult,
        body.is_classic,
    )
    .await
    {
        Ok(book) => {
            invalidate_book_caches(&state).await;
            // 書籍標題／封面／18+ 旗標異動會影響首頁「最新更新」列表，補清 updates 快取
            state.cache.invalidate_updates_all().await;
            HttpResponse::Ok().json(book)
        }
        Err(sqlx::Error::RowNotFound) => ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("update_book failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// AM-05: DELETE /api/books/:id — 刪除書籍（接受 public_id，向下相容舊 id）
// ---------------------------------------------------------------------------

#[delete("/books/{id}")]
async fn delete_book_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let ident = path.into_inner();
    let book = match resolve_book_by_ident(&state.db, ident).await {
        Ok(Some(book)) => book,
        Ok(None) => {
            return ApiError::not_found("book not found").error_response();
        }
        Err(e) => {
            log::error!("delete_book resolve failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    match delete_book_cascade(&state.db, book.id).await {
        Ok(true) => {
            invalidate_book_caches(&state).await;
            let repos = KvRepos::new(&state.redb);
            let _ = repos
                .latest_updates
                .remove_latest_update(&book.id.to_string());
            HttpResponse::Ok().json(serde_json::json!({
                "deleted": true,
                "id": book.id,
                "public_id": book.public_id,
            }))
        }
        Ok(false) => ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("delete_book_cascade failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// 統計累加：POST /api/books/{id}/view、POST /api/books/{id}/recommend
//
// 接受 public_id（向下相容內部 id）。每次呼叫累加 1，回傳最新計數。
// 收藏數不走這兩個端點：它由 `book_shelves` 實際筆數重算（見 auth.rs 書架 API）。
// ---------------------------------------------------------------------------

#[post("/books/{id}/view")]
async fn increment_book_view_handler(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let ident = path.into_inner();
    let book = match resolve_book_by_ident(&state.db, ident).await {
        Ok(Some(book)) => book,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("increment view resolve failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 記錄到多維度統計引擎（client_id × book_id 防刷去重，內訪客 cookie 首次寫入）
    let client = identify_client(&req);
    let recorded = state.stats.record_view(book.id, &client.key).await;

    // 僅在實際計數（未被 10 分鐘去重）時同步累加 books.view_count，
    // 確保舊欄位與 book_stats.views 共用同一套去重、不漂移。
    let view_count = if recorded {
        match increment_book_view_count(&state.db, book.id).await {
            Ok(Some(count)) => count,
            Ok(None) => return ApiError::not_found("book not found").error_response(),
            Err(e) => {
                log::error!("increment view failed: {}", e);
                return ApiError::from(e).error_response();
            }
        }
    } else {
        get_book_by_id(&state.db, book.id)
            .await
            .ok()
            .flatten()
            .map(|b| b.view_count)
            .unwrap_or(0)
    };

    invalidate_book_stats_caches(&state, book.public_id).await;
    let mut builder = HttpResponse::Ok();
    if let Some(cookie_value) = client.new_visitor_cookie {
        builder.cookie(visitor_cookie(&req, cookie_value));
    }
    builder.json(serde_json::json!({
        "id": book.id,
        "public_id": book.public_id,
        "view_count": view_count,
        "recorded": recorded,
    }))
}

#[post("/books/{id}/recommend")]
async fn increment_book_recommend_handler(
    req: HttpRequest,
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let ident = path.into_inner();
    let book = match resolve_book_by_ident(&state.db, ident).await {
        Ok(Some(book)) => book,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("increment recommend resolve failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 防刷去重：client_id × book_id，10 分鐘內重複推薦忽略
    let client = identify_client(&req);
    state.stats.record_vote(book.id, &client.key).await;

    match increment_book_recommend_count(&state.db, book.id).await {
        Ok(Some(recommend_count)) => {
            invalidate_book_stats_caches(&state, book.public_id).await;
            HttpResponse::Ok().json(serde_json::json!({
                "id": book.id,
                "public_id": book.public_id,
                "recommend_count": recommend_count,
            }))
        }
        Ok(None) => ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("increment recommend failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// POST /api/books/:id/recalculate-adult-ratio — 重新統計本書所有章節的成人內容比例
// ---------------------------------------------------------------------------

#[post("/books/{id}/recalculate-adult-ratio")]
async fn recalculate_book_adult_ratio_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let ident = path.into_inner();
    let book = match resolve_book_by_ident(&state.db, ident).await {
        Ok(Some(book)) => book,
        Ok(None) => return ApiError::not_found("book not found").error_response(),
        Err(e) => {
            log::error!("recalculate adult ratio resolve failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let chapters = match list_chapters_by_book(&state.db, book.id).await {
        Ok(chapters) => chapters,
        Err(e) => {
            log::error!("recalculate adult ratio list chapters failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let mut updated = 0usize;
    let mut failed = 0usize;

    for chapter in chapters {
        if chapter.content_length <= 0 {
            let _ = update_chapter_adult_stats(
                &state.db,
                chapter.id,
                crate::content_auditor::AdultContentStats::default(),
            )
            .await;
            continue;
        }

        match state
            .storage
            .read_chapter(
                chapter.content_offset as usize,
                chapter.content_length as usize,
            )
            .await
        {
            Ok(content) => {
                let stats = crate::content_auditor::analyze(&content);
                match update_chapter_adult_stats(&state.db, chapter.id, stats).await {
                    Ok(()) => updated += 1,
                    Err(e) => {
                        log::error!(
                            "recalculate adult ratio update chapter {} failed: {}",
                            chapter.id,
                            e
                        );
                        failed += 1;
                    }
                }
            }
            Err(e) => {
                log::error!(
                    "recalculate adult ratio read chapter {} failed: {}",
                    chapter.id,
                    e
                );
                failed += 1;
            }
        }
    }

    if let Err(e) = recalc_book_word_count(&state.db, book.id).await {
        log::error!("recalculate adult ratio update book failed: {}", e);
        return ApiError::from(e).error_response();
    }

    state.cache.invalidate_public_book_caches().await;

    let adult_ratio_avg = get_book_by_id(&state.db, book.id)
        .await
        .ok()
        .flatten()
        .map(|b| b.adult_ratio_avg)
        .unwrap_or(0);

    HttpResponse::Ok().json(serde_json::json!({
        "updated": updated,
        "failed": failed,
        "adult_ratio_avg": adult_ratio_avg,
    }))
}

// ---------------------------------------------------------------------------
// POST /api/books/import — 從 Markdown 導入書名／作者／簡介（受保護）
// ---------------------------------------------------------------------------

/// 書籍 Markdown 的解析結果（僅取表單需要的三個欄位）。
struct ImportedBook {
    title: String,
    author: String,
    description: String,
}

/// 去除行內 Markdown 粗體標記與多餘空白。
fn clean_inline(value: &str) -> String {
    value
        .replace("**", "")
        .replace("__", "")
        .trim()
        .trim_matches('*')
        .trim()
        .to_string()
}

/// 解析 `**作者：** 羅森·弄玉`、`作者: xxx` 等格式。
fn parse_author_line(line: &str) -> Option<String> {
    let cleaned = line
        .trim()
        .trim_start_matches(|c: char| matches!(c, '-' | '*' | '+'))
        .replace("**", "");
    let (key, value) = cleaned
        .split_once('：')
        .or_else(|| cleaned.split_once(':'))?;
    if !matches!(key.trim(), "作者" | "Author" | "author") {
        return None;
    }
    let value = clean_inline(value);
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

/// 取出 `## 簡介`（或「简介」）到下一個標題之間的段落。
fn parse_description(md: &str) -> String {
    let mut in_description = false;
    let mut lines: Vec<&str> = Vec::new();

    for line in md.lines() {
        let trimmed = line.trim();

        if let Some(rest) = trimmed.strip_prefix("##") {
            // 已經在簡介區塊內又遇到下一個標題 → 結束
            if in_description {
                break;
            }
            let heading = rest.trim();
            if heading.contains("簡介")
                || heading.contains("简介")
                || heading.eq_ignore_ascii_case("description")
            {
                in_description = true;
            }
            continue;
        }

        if in_description {
            if trimmed.starts_with('#') {
                break;
            }
            lines.push(line);
        }
    }

    lines.join("\n").trim().to_string()
}

/// 解析書籍資訊 Markdown：只取書名（第一個 H1）、作者、簡介。
fn parse_book_markdown(md: &str) -> Result<ImportedBook, String> {
    let title = md
        .lines()
        .find_map(|line| line.trim().strip_prefix("# ").map(clean_inline))
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "book title (H1) not found in md file".to_string())?;

    let author = md
        .lines()
        .find_map(parse_author_line)
        .ok_or_else(|| "author not found in md file".to_string())?;

    Ok(ImportedBook {
        title,
        author,
        description: parse_description(md),
    })
}

/// 導入 md 書籍資訊：與章節導入相同採 multipart 上傳，
/// 只回傳解析結果，由前端填入表單，使用者按保存才寫入資料庫。
#[post("/books/import")]
async fn import_book_handler(_user: AuthUser, mut payload: Multipart) -> HttpResponse {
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
        Some(content) if !content.is_empty() => content,
        _ => return ApiError::bad_request("file is required").error_response(),
    };

    let md_text = String::from_utf8_lossy(&file_content);
    match parse_book_markdown(&md_text) {
        Ok(book) => HttpResponse::Ok().json(serde_json::json!({
            "title": book.title,
            "author": book.author,
            "description": book.description,
        })),
        Err(message) => ApiError::bad_request(message).error_response(),
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_books_handler).service(get_book_handler).service(create_book_handler).service(update_book_handler).service(delete_book_handler);
    cfg.service(import_book_handler);
    cfg.service(increment_book_view_handler).service(increment_book_recommend_handler);
    cfg.service(recalculate_book_adult_ratio_handler);
}

#[cfg(test)]
mod import_tests {
    use super::parse_book_markdown;

    const SAMPLE: &str = "# 阿里布達年代記\n\n\
![封面圖](http://www.jinshuzhijia.com/pic/1070.jpg)\n\n\
**作者：** 羅森·弄玉\n\n\
**語言：** zh-CN\n\n\
## 簡介\n\
主要講述了一個不懂人心、渴望溫情的少年，在黃土大陸中各大最強者的寰肆追殺之中，\n\
運用智慧屢屢化險為夷，抱得美人歸的故事。\n\n\
## 目錄\n\
1. [第一章 迷姦少女](./0001.md)\n";

    #[test]
    fn parses_title_author_and_description() {
        let parsed = parse_book_markdown(SAMPLE).expect("sample should parse");
        assert_eq!(parsed.title, "阿里布達年代記");
        assert_eq!(parsed.author, "羅森·弄玉");
        assert!(parsed.description.starts_with("主要講述了一個不懂人心"));
        assert!(parsed.description.contains("抱得美人歸的故事。"));
        assert!(!parsed.description.contains("第一章 迷姦少女"));
    }

    #[test]
    fn accepts_halfwidth_colon_and_plain_author_line() {
        let md = "# 書名\n\n作者: 某作者\n\n## 簡介\n簡短介紹。\n";
        let parsed = parse_book_markdown(md).expect("should parse");
        assert_eq!(parsed.author, "某作者");
        assert_eq!(parsed.description, "簡短介紹。");
    }

    #[test]
    fn missing_title_or_author_is_rejected() {
        assert!(parse_book_markdown("沒有標題\n作者：某人\n").is_err());
        assert!(parse_book_markdown("# 書名\n沒有作者\n").is_err());
    }

    #[test]
    fn description_is_optional() {
        let parsed = parse_book_markdown("# 書名\n作者：某人\n").expect("should parse");
        assert_eq!(parsed.description, "");
    }
}
