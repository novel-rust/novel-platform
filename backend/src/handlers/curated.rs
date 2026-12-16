//! 精選榜單 API（強力推薦 / 新書精選 / 經典完結）
//!
//! - `GET /api/curated?list_type=strongly|new|classic` — 榜單條目（依序）
//! - `POST /api/curated` — 搜尋後加入（受保護，body: `{list_type, book_id}`）
//! - `DELETE /api/curated/:id` — 移除條目（受保護）
//! - `PUT /api/curated/reorder` — 自由排序（受保護，body: `{list_type, book_ids: [...]}`）
//!
//! 錯誤回傳一律使用 `ApiError`（E-02 統一 `{error, message}` 形狀）。

use actix_web::error::ResponseError;
use actix_web::{delete, get, post, put, web, HttpResponse};
use serde::{Deserialize, Serialize};
use serde_json;

use crate::cache::curated_key;
use crate::db::{add_curated, get_book_by_id, list_curated, remove_curated, reorder_curated};
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::kv::KvRepos;
use crate::AppState;

#[derive(Debug, Deserialize)]
struct ListCuratedQuery {
    list_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AddCuratedRequest {
    list_type: String,
    book_id: i32,
}

/// 生成精選榜單快取請求
#[derive(Debug, Deserialize, Serialize)]
struct GenerateCacheRequest {
    list_type: String,
}

#[derive(Debug, Deserialize)]
struct ReorderRequest {
    list_type: String,
    book_ids: Vec<i32>,
}

fn normalize_list_type(raw: Option<&String>) -> Option<String> {
    match raw.map(|s| s.as_str()) {
        Some("strongly") | Some("new") | Some("classic") => raw.cloned(),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// GET /api/curated
// ---------------------------------------------------------------------------

#[get("/curated")]
async fn list_curated_handler(
    state: web::Data<AppState>,
    query: web::Query<ListCuratedQuery>,
) -> HttpResponse {
    let list_type = match normalize_list_type(query.list_type.as_ref()) {
        Some(t) => t,
        None => {
            return ApiError::bad_request("list_type must be 'strongly', 'new' or 'classic'")
                .error_response();
        }
    };

    // 1. 先查 Moka 精選榜單快取
    let cache_key = curated_key(&list_type);
    if let Some(cached) = state.cache.get_curated(&cache_key).await {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&cached) {
            return HttpResponse::Ok().json(value);
        }
        // 解析失敗視為未命中，繼續查 DB
    }

    // 2. 查 SQLite 並回填快取
    match list_curated(&state.db, &list_type).await {
        Ok(items) => {
            let json_str = serde_json::to_string(&items).unwrap_or_default();

            // 回填 Moka 快取
            let _ = state.cache.set_curated(&cache_key, json_str.clone()).await;

            // 回填 Redb KV 快取
            let repos = KvRepos::new(&state.redb);
            let _ = repos.hot_cache.set_hot_cache(&cache_key, &json_str);

            HttpResponse::Ok().json(items)
        }
        Err(e) => {
            log::error!("list_curated failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// POST /api/curated（受保護）
// ---------------------------------------------------------------------------

#[post("/curated")]
async fn add_curated_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<AddCuratedRequest>,
) -> HttpResponse {
    let list_type = match normalize_list_type(Some(&body.list_type)) {
        Some(t) => t,
        None => {
            return ApiError::bad_request("list_type must be 'strongly', 'new' or 'classic'")
                .error_response();
        }
    };
    // 書籍必須存在
    match get_book_by_id(&state.db, body.book_id).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            return ApiError::not_found("book not found").error_response();
        }
        Err(e) => {
            log::error!("get_book failed: {}", e);
            return ApiError::from(e).error_response();
        }
    }
    match add_curated(&state.db, &list_type, body.book_id).await {
        Ok(item) => {
            state.cache.remove_curated(&curated_key(&list_type)).await;
            HttpResponse::Created().json(item)
        }
        Err(e) => {
            log::error!("add_curated failed: {}", e);
            if e.to_string().contains("UNIQUE") {
                ApiError::conflict("book already in this list").error_response()
            } else {
                ApiError::from(e).error_response()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/curated/cache — 生成精選榜單快取（受保護，body: `{list_type}`）
// ---------------------------------------------------------------------------

#[put("/curated/cache")]
async fn generate_curated_cache_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<GenerateCacheRequest>,
) -> HttpResponse {
    let list_type = match normalize_list_type(Some(&body.list_type)) {
        Some(t) => t,
        None => {
            return ApiError::bad_request("list_type must be 'strongly', 'new' or 'classic'")
                .error_response();
        }
    };

    // 查詢 SQLite 精選榜單條目
    match list_curated(&state.db, &list_type).await {
        Ok(items) => {
            let count = items.len();
            let json_str = serde_json::to_string(&items).unwrap_or_default();
            let cache_key = curated_key(&list_type);

            // 寫入 Moka 快取
            state.cache.set_curated(&cache_key, json_str.clone()).await;

            // 寫入 Redb KV 快取
            let repos = KvRepos::new(&state.redb);
            let _ = repos.hot_cache.set_hot_cache(&cache_key, &json_str);

            HttpResponse::Ok().json(serde_json::json!({
                "cached": true,
                "list_type": list_type,
                "count": count,
            }))
        }
        Err(e) => {
            log::error!("generate_curated_cache failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// DELETE /api/curated/:id（受保護）
// ---------------------------------------------------------------------------

#[delete("/curated/{id}")]
async fn remove_curated_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();
    match remove_curated(&state.db, id).await {
        Ok(true) => {
            // 刪除後清空三種榜單快取，避免後續 GET 讀到舊資料
            for list_type in ["strongly", "new", "classic"] {
                state.cache.remove_curated(&curated_key(list_type)).await;
            }
            HttpResponse::Ok().json(serde_json::json!({
                "deleted": true,
                "id": id,
            }))
        }
        Ok(false) => ApiError::not_found("curated item not found").error_response(),
        Err(e) => {
            log::error!("remove_curated failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/curated/reorder（受保護）
// ---------------------------------------------------------------------------

#[put("/curated/reorder")]
async fn reorder_curated_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<ReorderRequest>,
) -> HttpResponse {
    let list_type = match normalize_list_type(Some(&body.list_type)) {
        Some(t) => t,
        None => {
            return ApiError::bad_request("list_type must be 'strongly', 'new' or 'classic'")
                .error_response();
        }
    };
    match reorder_curated(&state.db, &list_type, &body.book_ids).await {
        Ok(()) => {
            state.cache.remove_curated(&curated_key(&list_type)).await;
            match list_curated(&state.db, &list_type).await {
                Ok(items) => HttpResponse::Ok().json(items),
                Err(e) => {
                    log::error!("list_curated failed: {}", e);
                    ApiError::from(e).error_response()
                }
            }
        }
        Err(e) => {
            log::error!("reorder_curated failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_curated_handler)
        .service(add_curated_handler)
        .service(remove_curated_handler)
        .service(reorder_curated_handler)
        .service(generate_curated_cache_handler);
}
