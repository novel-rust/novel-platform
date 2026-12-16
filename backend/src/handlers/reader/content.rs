//! 讀者端內容 API：書籍詳情、目錄、章節、相關推薦、搜尋

use actix_web::error::ResponseError;
use actix_web::{get, web, HttpResponse};
use serde::Deserialize;
use serde::Serialize;
use serde_json;

use crate::db::models::Chapter;
use crate::db::reader_repository::{
    get_book_adult_flags, get_public_book_by_public_id, list_public_related,
    search_public_books, PublicBookRow,
};
use crate::db::repository::{list_book_tags, list_visible_chapters_by_book};
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::{
    BookDetailDto, BookSummaryDto, CatalogueChapterDto, CatalogueDto, CatalogueVolumeDto,
    ChapterContentDto, PaginatedDto, iso8601,
};
use crate::AppState;

const DEFAULT_CATEGORY_GROUP: &str = "作品題材";

fn chapter_url_id(chapter: &Chapter) -> i64 {
    chapter
        .public_id
        .unwrap_or_else(|| chapter.chapter_num as i64)
}

fn pick_category(tags: &[crate::db::models::Tag]) -> (String, Option<i32>) {
    let tag = tags
        .iter()
        .find(|t| t.group_name == DEFAULT_CATEGORY_GROUP)
        .or_else(|| tags.first());
    match tag {
        Some(t) => (t.name.clone(), Some(t.id)),
        None => (String::new(), None),
    }
}

async fn load_book(
    state: &AppState,
    public_id: i64,
) -> Result<PublicBookRow, HttpResponse> {
    match get_public_book_by_public_id(&state.db, public_id).await {
        Ok(Some(row)) => Ok(row),
        Ok(None) => Err(ApiError::not_found("book not found").error_response()),
        Err(e) => {
            log::error!("get public book failed: {}", e);
            Err(ApiError::from(e).error_response())
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/reader/books/{public_id}
// ---------------------------------------------------------------------------

#[get("/books/{book_id}")]
async fn get_book_detail(
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let row = match load_book(&state, path.into_inner()).await {
        Ok(row) => row,
        Err(resp) => return resp,
    };
    let book_id = row.id;
    let mut detail = BookDetailDto::from_row(row);

    // 查詢完整標籤（含 id），供前端連結 /library?tag={id}
    match list_book_tags(&state.db, book_id).await {
        Ok(tags) => {
            detail.tag_ids = tags.iter().map(|t| t.id).collect();
            detail.book.tags = tags.into_iter().map(|t| t.name).collect();
        }
        Err(e) => {
            log::error!("list book tags failed: {}", e);
        }
    }

    HttpResponse::Ok().json(detail)
}

// ---------------------------------------------------------------------------
// GET /api/reader/books/{public_id}/catalogue
// ---------------------------------------------------------------------------

#[get("/books/{book_id}/catalogue")]
async fn get_catalogue(
    state: web::Data<AppState>,
    path: web::Path<i64>,
) -> HttpResponse {
    let book = match load_book(&state, path.into_inner()).await {
        Ok(row) => row,
        Err(resp) => return resp,
    };

    let chapters = match list_visible_chapters_by_book(&state.db, book.id).await {
        Ok(chapters) => chapters,
        Err(e) => {
            log::error!("list visible chapters failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let mut volumes: Vec<CatalogueVolumeDto> = Vec::new();
    for chapter in chapters {
        let title = if chapter.volume_name.trim().is_empty() {
            "正文".to_string()
        } else {
            chapter.volume_name.clone()
        };

        if volumes.last().map(|v| v.title != title).unwrap_or(true) {
            volumes.push(CatalogueVolumeDto {
                id: format!("v{}", volumes.len() + 1),
                title,
                chapters: Vec::new(),
            });
        }

        if let Some(volume) = volumes.last_mut() {
            volume.chapters.push(CatalogueChapterDto {
                num: chapter.chapter_num,
                title: chapter.chapter_title,
                word_count: chapter.word_count,
                adult_ratio: chapter.adult_ratio,
                created_at: iso8601(&chapter.created_at),
                public_id: chapter.public_id,
            });
        }
    }

    HttpResponse::Ok().json(CatalogueDto { volumes })
}

// ---------------------------------------------------------------------------
// GET /api/reader/books/{public_id}/chapters/{chapter}
//
// `chapter` 接受 chapter public_id（舊連結）或 chapter_num（新連結）。
// ---------------------------------------------------------------------------

#[get("/books/{book_id}/chapters/{chapter}")]
async fn get_chapter_content(
    state: web::Data<AppState>,
    path: web::Path<(i64, i64)>,
) -> HttpResponse {
    let (book_ident, chapter_ident) = path.into_inner();

    // 章節內容快取：Moka，TTL 30 分鐘；超過容量由 Moka 淘汰最久未使用的條目。
    let cache_key = format!("reader:chapter:{}:{}", book_ident, chapter_ident);

    // 1. 先查 Moka 章節快取（TTL 30 分鐘）
    if let Some(cached) = state.cache.get_chapter(&cache_key).await {
        if let Ok(dto) = serde_json::from_str::<ChapterContentDto>(&cached) {
            return HttpResponse::Ok().json(dto);
        }
        // 解析失敗視為未命中，繼續查 DB 並重新回填
    }

    let book = match load_book(&state, book_ident).await {
        Ok(row) => row,
        Err(resp) => return resp,
    };

    let chapters = match list_visible_chapters_by_book(&state.db, book.id).await {
        Ok(chapters) => chapters,
        Err(e) => {
            log::error!("list visible chapters failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let index = chapters
        .iter()
        .position(|c| c.public_id == Some(chapter_ident))
        .or_else(|| {
            chapters
                .iter()
                .position(|c| c.chapter_num as i64 == chapter_ident)
        });

    let Some(index) = index else {
        return ApiError::not_found("chapter not found").error_response();
    };
    let chapter = &chapters[index];

    let content = match state
        .storage
        .read_chapter(
            chapter.content_offset as usize,
            chapter.content_length as usize,
        )
        .await
    {
        Ok(content) => content,
        Err(e) => {
            log::error!("read chapter content failed: {}", e);
            return ApiError::internal_error("failed to read chapter content").error_response();
        }
    };

    let tags = match list_book_tags(&state.db, book.id).await {
        Ok(tags) => tags,
        Err(e) => {
            log::error!("list book tags failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    let (category, category_tag_id) = pick_category(&tags);

    let dto = ChapterContentDto {
        book_id: book.public_id.to_string(),
        book_title: book.title,
        book_category: category,
        category_tag_id,
        author: book.author,
        chapter_num: chapter.chapter_num,
        chapter_title: chapter.chapter_title.clone(),
        word_count: chapter.word_count,
        content: content
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect(),
        prev_chapter: index.checked_sub(1).map(|i| chapters[i].public_id).flatten(),
        next_chapter: chapters.get(index + 1).map(|c| c.public_id).flatten(),
        updated_at: iso8601(&chapter.created_at),
    };

    // 2. 回填 Moka 章節快取（TTL 30 分鐘）
    if let Ok(json) = serde_json::to_string(&dto) {
        let _ = state.cache.set_chapter(&cache_key, json).await;
    }

    HttpResponse::Ok().json(dto)
}

// ---------------------------------------------------------------------------
// GET /api/reader/books/{public_id}/related?limit=10
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct RelatedQuery {
    limit: Option<i32>,
}

#[get("/books/{book_id}/related")]
async fn get_related(
    state: web::Data<AppState>,
    path: web::Path<i64>,
    query: web::Query<RelatedQuery>,
) -> HttpResponse {
    let book = match load_book(&state, path.into_inner()).await {
        Ok(row) => row,
        Err(resp) => return resp,
    };
    let limit = query.limit.unwrap_or(10).clamp(1, 30);
    let cache_key = format!("related:{}:{}", book.public_id, limit);

    // Moka 快取（TTL 1 天）：命中直接回傳
    if let Some(cached) = state.cache.get_related(&cache_key).await {
        if let Ok(items) = serde_json::from_str::<Vec<BookSummaryDto>>(&cached) {
            return HttpResponse::Ok().json(items);
        }
    }

    let rows = match list_public_related(&state.db, book.id, limit).await {
        Ok(rows) => rows,
        Err(e) => {
            log::error!("list related books failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let items: Vec<BookSummaryDto> = rows.into_iter().map(BookSummaryDto::from_row).collect();
    if let Ok(json) = serde_json::to_string(&items) {
        state.cache.set_related(&cache_key, json).await;
    }
    HttpResponse::Ok().json(items)
}

// ---------------------------------------------------------------------------
// GET /api/reader/search?q=&page=&pageSize=
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct SearchQuery {
    q: Option<String>,
    page: Option<i32>,
    #[serde(alias = "pageSize")]
    page_size: Option<i32>,
}

#[get("/search")]
async fn search_handler(
    state: web::Data<AppState>,
    query: web::Query<SearchQuery>,
) -> HttpResponse {
    let keyword = query.q.as_deref().unwrap_or("").trim();
    if keyword.is_empty() {
        return ApiError::bad_request("query parameter 'q' is required").error_response();
    }

    // 記錄搜尋關鍵字（Redb 每日計數；背景執行不影響回應）
    crate::search_trends::record_search(state.redb.clone(), keyword.to_string());

    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 60);

    match search_public_books(&state.db, keyword, page, page_size).await {
        Ok((rows, total)) => {
            let items: Vec<BookSummaryDto> =
                rows.into_iter().map(BookSummaryDto::from_row).collect();
            HttpResponse::Ok().json(PaginatedDto::new(items, page, page_size, total))
        }
        Err(e) => {
            log::error!("search_public_books failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/reader/book-meta?ids=1,2,3 — 批次查詢 18+ 旗標
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct BookMetaQuery {
    ids: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BookMetaDto {
    /// 內部 id（相容舊本機紀錄）
    id: String,
    /// 對外 public_id（可能為 null）
    public_id: Option<String>,
    is_adult: bool,
}

#[get("/book-meta")]
async fn book_meta_handler(
    state: web::Data<AppState>,
    query: web::Query<BookMetaQuery>,
) -> HttpResponse {
    let ids: Vec<i64> = query
        .ids
        .as_deref()
        .unwrap_or("")
        .split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .take(100)
        .collect();

    match get_book_adult_flags(&state.db, &ids).await {
        Ok(rows) => {
            let items: Vec<BookMetaDto> = rows
                .into_iter()
                .map(|row| BookMetaDto {
                    id: row.id.to_string(),
                    public_id: row.public_id.map(|id| id.to_string()),
                    is_adult: row.is_adult,
                })
                .collect();
            HttpResponse::Ok().json(items)
        }
        Err(e) => {
            log::error!("get_book_adult_flags failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/reader/search/suggestions — 導航欄搜尋推薦詞（每日 Top 10）
// ---------------------------------------------------------------------------

#[get("/search/suggestions")]
async fn search_suggestions_handler(state: web::Data<AppState>) -> HttpResponse {
    match crate::search_trends::get_suggestions(&state).await {
        Ok(items) => HttpResponse::Ok().json(serde_json::json!({ "items": items })),
        Err(e) => {
            log::error!("get search suggestions failed: {e}");
            ApiError::internal_error("failed to build search suggestions").error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(get_book_detail)
        .service(get_catalogue)
        .service(get_chapter_content)
        .service(get_related)
        .service(book_meta_handler)
        .service(search_suggestions_handler)
        .service(search_handler);
}
