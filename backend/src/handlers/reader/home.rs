//! 讀者端首頁聚合 API：banners、curated、updates、home

use actix_web::error::ResponseError;
use actix_web::{get, web, HttpResponse};
use serde::Deserialize;
use serde_json;

use crate::cache::curated_key;
use crate::db::models::Banner;
use crate::db::reader_repository::{
    get_public_book_by_id, list_public_books, PublicBookFilter, PublicBookRow,
};
use crate::db::repository::{list_banners_enabled, list_curated};
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::{
    BannerDto, BookSummaryDto, CuratedGroupDto, HomeDto, PaginatedDto, RankedBookDto,
};
use crate::kv::KvRepos;
use crate::AppState;

const CURATED_TYPES: &[&str] = &["strongly", "new", "classic"];

fn banners_dto(rows: Vec<Banner>) -> Vec<BannerDto> {
    rows.into_iter()
        .map(|b| BannerDto {
            id: b.id,
            image_url: b.image_url,
            title: b.title,
            link_url: b.link_url,
            sort_order: b.sort_order,
        })
        .collect()
}

async fn load_curated_rows(
    state: &AppState,
    list_type: &str,
) -> Result<Vec<PublicBookRow>, sqlx::Error> {
    let items = list_curated(&state.db, list_type).await?;
    let mut rows = Vec::new();
    for item in items {
        if let Some(row) = get_public_book_by_id(&state.db, item.book_id).await? {
            rows.push(row);
        }
    }
    Ok(rows)
}

fn curated_group(rows: &[PublicBookRow]) -> CuratedGroupDto {
    let featured = rows
        .first()
        .cloned()
        .map(BookSummaryDto::from_row);
    let recommended = rows
        .iter()
        .skip(1)
        .take(3)
        .cloned()
        .map(BookSummaryDto::from_row)
        .collect();
    let ranked = rows
        .iter()
        .enumerate()
        .map(|(index, row)| RankedBookDto {
            book: BookSummaryDto::from_row(row.clone()),
            rank: index as i32 + 1,
            metric: row.recommend_count,
        })
        .collect();

    CuratedGroupDto {
        featured,
        recommended,
        ranked,
    }
}

// ---------------------------------------------------------------------------
// 首頁區塊快取輔助函數
// ---------------------------------------------------------------------------

/// 精選榜單原始列表（主編私藏 / 新墨登場 / 全本典藏）：
/// Moka → Redb KV → SQLite；命中回傳，未命中寫回 Moka + KV，快取不設過期時間。
async fn fetch_curated_rows(
    state: &AppState,
    list_type: &str,
) -> Result<Vec<PublicBookRow>, sqlx::Error> {
    let cache_key = curated_key(list_type);

    // 1. 先查 Moka 快取（無過期時間）
    if let Some(cached) = state.cache.get_curated(&cache_key).await {
        if let Ok(rows) = serde_json::from_str::<Vec<PublicBookRow>>(&cached) {
            return Ok(rows);
        }
    }

    // 2. Moka 未命中，查 Redb KV 快取
    let repos = KvRepos::new(&state.redb);
    if let Ok(Some(cached)) = repos.hot_cache.get_hot_cache(&cache_key) {
        if let Ok(rows) = serde_json::from_str::<Vec<PublicBookRow>>(&cached) {
            // 回填 Moka 快取
            let _ = state.cache.set_curated(&cache_key, cached.clone()).await;
            return Ok(rows);
        }
    }

    // 3. KV 亦未命中，查 SQLite 並回填快取
    let rows = load_curated_rows(state, list_type).await?;
    let json_str = serde_json::to_string(&rows).unwrap_or_default();

    // 回填 Moka 快取（不設過期時間）
    let _ = state.cache.set_curated(&cache_key, json_str.clone()).await;
    // 回填 Redb KV 快取（curated:new 等鍵即會被保存）
    let _ = repos.hot_cache.set_hot_cache(&cache_key, &json_str);

    Ok(rows)
}

/// 最近更新／最近完結（深夜新章 / 新近終章）：
/// Moka → SQLite；命中回傳，未命中寫回 Moka，快取 TTL 1 小時。
async fn fetch_updates_page(
    state: &AppState,
    tag_id: Option<i32>,
    status: &str,
    page: i32,
    page_size: i32,
) -> Result<PaginatedDto<BookSummaryDto>, sqlx::Error> {
    let cache_key = updates_cache_key(tag_id, status);

    // 1. 先查 Moka 快取（TTL 1 小時）
    if let Some(cached) = state.cache.get_updates(&cache_key).await {
        if let Ok(body) = serde_json::from_str::<PaginatedDto<BookSummaryDto>>(&cached) {
            return Ok(body);
        }
    }

    // 2. Moka 未命中，查 SQLite 並回填 Moka
    let filter = PublicBookFilter {
        tag_ids: tag_id.into_iter().collect(),
        status: status.to_string(),
        sort: "latest".to_string(),
        page,
        page_size,
        has_chapters: true,
        classic_only: false,
    };
    let (rows, total) = list_public_books(&state.db, &filter).await?;
    let items: Vec<BookSummaryDto> = rows.into_iter().map(BookSummaryDto::from_row).collect();
    let body = PaginatedDto::new(items, page, page_size, total);
    if let Ok(json) = serde_json::to_string(&body) {
        state.cache.set_updates(&cache_key, json).await;
    }
    Ok(body)
}

// ---------------------------------------------------------------------------
// GET /api/reader/banners
// ---------------------------------------------------------------------------

#[get("/banners")]
async fn banners_handler(state: web::Data<AppState>) -> HttpResponse {
    // 輪播圖快取：Moka → SQLite；命中回傳，未命中寫回 Moka，快取不設過期時間。
    const BANNERS_CACHE_KEY: &str = "banners:list";

    if let Some(cached) = state.cache.get_banners(BANNERS_CACHE_KEY).await {
        if let Ok(banners) = serde_json::from_str::<Vec<BannerDto>>(&cached) {
            return HttpResponse::Ok().json(banners);
        }
    }

    match list_banners_enabled(&state.db).await {
        Ok(rows) => {
            let banners = banners_dto(rows);
            if let Ok(json) = serde_json::to_string(&banners) {
                let _ = state.cache.set_banners(BANNERS_CACHE_KEY, json).await;
            }
            HttpResponse::Ok().json(banners)
        }
        Err(e) => {
            log::error!("list banners failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/reader/curated/{strongly|new|classic}
// ---------------------------------------------------------------------------

#[get("/curated/{list_type}")]
async fn curated_handler(
    state: web::Data<AppState>,
    path: web::Path<String>,
) -> HttpResponse {
    let list_type = path.into_inner();
    if !CURATED_TYPES.contains(&list_type.as_str()) {
        return ApiError::bad_request("list_type must be 'strongly', 'new' or 'classic'")
            .error_response();
    }

    let rows = match fetch_curated_rows(&state, &list_type).await {
        Ok(rows) => rows,
        Err(e) => {
            log::error!("load curated rows failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    HttpResponse::Ok().json(curated_group(&rows))
}

// ---------------------------------------------------------------------------
// GET /api/reader/updates?page=&pageSize=&tag_id=&status=
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct UpdatesQuery {
    page: Option<i32>,
    #[serde(alias = "pageSize")]
    page_size: Option<i32>,
    /// 標籤 id（None = 全部）
    tag_id: Option<i32>,
    /// all / completed（最近更新 / 最近完結）
    status: Option<String>,
}

fn updates_cache_key(tag_id: Option<i32>, status: &str) -> String {
    let tag = tag_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "all".to_string());
    format!("updates:{tag}:{status}")
}

#[get("/updates")]
async fn updates_handler(
    state: web::Data<AppState>,
    query: web::Query<UpdatesQuery>,
) -> HttpResponse {
    let page = query.page.unwrap_or(1).max(1);
    let page_size = query.page_size.unwrap_or(20).clamp(1, 60);
    let tag_id = query.tag_id;
    let status = match query.status.as_deref().map(str::trim) {
        Some("completed") => "completed".to_string(),
        _ => "all".to_string(),
    };

    match fetch_updates_page(&state, tag_id, &status, page, page_size).await {
        Ok(body) => HttpResponse::Ok().json(body),
        Err(e) => {
            log::error!("list updates failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/reader/home
// ---------------------------------------------------------------------------

#[get("/home")]
async fn home_handler(state: web::Data<AppState>) -> HttpResponse {
    // 首頁一次回傳所有區塊，避免多個 round-trip
    let banners = match list_banners_enabled(&state.db).await {
        Ok(rows) => banners_dto(rows),
        Err(e) => {
            log::error!("home banners failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let recommendations = {
        let filter = PublicBookFilter {
            sort: "hot".to_string(),
            page_size: 14,
            ..Default::default()
        };
        match list_public_books(&state.db, &filter).await {
            Ok((rows, _)) => rows
                .into_iter()
                .map(BookSummaryDto::from_row)
                .collect::<Vec<_>>(),
            Err(e) => {
                log::error!("home recommendations failed: {}", e);
                return ApiError::from(e).error_response();
            }
        }
    };

    // 主編私藏（strongly）、新墨登場（new）、全本典藏（classic）：
    // 全部走快取（Moka → KV → SQLite，無過期時間），因此 curated:new 亦會寫入 KV。
    let strongly_rows = match fetch_curated_rows(&state, "strongly").await {
        Ok(rows) => rows,
        Err(e) => {
            log::error!("home strongly failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    let new_rows = match fetch_curated_rows(&state, "new").await {
        Ok(rows) => rows,
        Err(e) => {
            log::error!("home new books failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };
    let classic_rows = match fetch_curated_rows(&state, "classic").await {
        Ok(rows) => rows,
        Err(e) => {
            log::error!("home classic failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 深夜新章 / 新近終章（updates）：走快取（Moka → SQLite，TTL 1 小時）
    let updates = match fetch_updates_page(&state, None, "all", 1, 8).await {
        Ok(body) => body.items,
        Err(e) => {
            log::error!("home updates failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    let new_books: Vec<BookSummaryDto> = new_rows
        .iter()
        .take(9)
        .cloned()
        .map(BookSummaryDto::from_row)
        .collect();
    let new_books_rank: Vec<RankedBookDto> = new_rows
        .iter()
        .take(10)
        .enumerate()
        .map(|(index, row)| RankedBookDto {
            book: BookSummaryDto::from_row(row.clone()),
            rank: index as i32 + 1,
            metric: row.view_count,
        })
        .collect();

    HttpResponse::Ok().json(HomeDto {
        banners,
        recommendations,
        strongly: curated_group(&strongly_rows),
        new_books,
        new_books_rank,
        classic: curated_group(&classic_rows),
        updates,
    })
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(banners_handler)
        .service(curated_handler)
        .service(updates_handler)
        .service(home_handler);
}
