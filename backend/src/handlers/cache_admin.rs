//! Moka 快取管理 API（後台管理）
//!
//! 提供 Moka 記憶體快取的管理功能：
//! - 列出所有追蹤的 key
//! - 取得某 key 的 value
//! - 刪除某 key
//! - 清空某類型快取
//! - 清空所有快取

use actix_web::{delete, get, put, web, HttpResponse};
use actix_web::ResponseError;
use serde::{Deserialize, Serialize};

use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::AppState;

// ---------------------------------------------------------------------------
// GET /api/cache — 列出快取 key（支援分頁與 key 搜尋）
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct CacheEntry {
    pub cache_type: String,
    pub key: String,
    pub value: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CacheListResponse {
    pub entries: Vec<CacheEntry>,
    pub count: usize,
    pub total: usize,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug, Deserialize)]
pub struct ListCacheQuery {
    limit: Option<usize>,
    offset: Option<usize>,
    /// 依 key 名稱模糊搜尋（不分大小寫）
    search: Option<String>,
    /// 只列出指定快取類型（省略或 `all` 表示全部）
    cache_type: Option<String>,
}

#[get("/cache")]
pub async fn list_cache_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    query: web::Query<ListCacheQuery>,
) -> HttpResponse {
    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0);
    let search = query
        .search
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase();
    let cache_type_filter = match query.cache_type.as_deref() {
        None | Some("") | Some("all") => None,
        Some(t) => Some(t.to_string()),
    };

    // HashSet 的迭代順序不穩定，排序後分頁才會穩定
    let mut keys = state.cache.list_all_keys();
    keys.sort();
    if let Some(ref cache_type) = cache_type_filter {
        keys.retain(|(t, _key)| t == cache_type);
    }
    if !search.is_empty() {
        keys.retain(|(_cache_type, key)| key.to_lowercase().contains(&search));
    }

    let total = keys.len();
    let start = offset.min(total);
    let end = (start + limit).min(total);

    let mut entries = Vec::with_capacity(end - start);
    for (cache_type, key) in &keys[start..end] {
        let value = match cache_type.as_str() {
            "hot_books" => state.cache.get_hot_books(key).await,
            "chapters" => state.cache.get_chapter(key).await,
            "details" => state.cache.get_details(key).await,
            "banners" => state.cache.get_banners(key).await,
            "tags" => state.cache.get_tags(key).await,
            "new_books" => state.cache.get_new_books(key).await,
            "curated" => state.cache.get_curated(key).await,
            "updates" => state.cache.get_updates(key).await,
            "for_you" => state.cache.get_for_you(key).await,
            _ => None,
        };
        entries.push(CacheEntry {
            cache_type: cache_type.clone(),
            key: key.clone(),
            value,
        });
    }

    let count = entries.len();
    HttpResponse::Ok().json(CacheListResponse {
        entries,
        count,
        total,
        limit,
        offset,
    })
}

// ---------------------------------------------------------------------------
// GET /api/cache/{type}/{key} — 取得某 key 的 value
// ---------------------------------------------------------------------------

#[get("/cache/{cache_type}/{key:.*}")]
pub async fn get_cache_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> HttpResponse {
    let (cache_type, key) = path.into_inner();

    let value = match cache_type.as_str() {
        "hot_books" => state.cache.get_hot_books(&key).await,
        "chapters" => state.cache.get_chapter(&key).await,
        "details" => state.cache.get_details(&key).await,
        "banners" => state.cache.get_banners(&key).await,
        "tags" => state.cache.get_tags(&key).await,
        "new_books" => state.cache.get_new_books(&key).await,
        "curated" => state.cache.get_curated(&key).await,
        "updates" => state.cache.get_updates(&key).await,
        "for_you" => state.cache.get_for_you(&key).await,
        _ => return ApiError::not_found("unknown cache type").error_response(),
    };

    match value {
        Some(v) => HttpResponse::Ok().json(serde_json::json!({
            "cache_type": cache_type,
            "key": key,
            "value": v,
        })),
        None => ApiError::not_found("cache key not found").error_response(),
    }
}

// ---------------------------------------------------------------------------
// PUT /api/cache/{type}/{key} — 修改某 key 的 value
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct UpdateCacheRequest {
    pub value: String,
}

#[put("/cache/{cache_type}/{key:.*}")]
pub async fn update_cache_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
    body: web::Json<UpdateCacheRequest>,
) -> HttpResponse {
    let (cache_type, key) = path.into_inner();

    if !["hot_books", "chapters", "details", "banners", "tags", "new_books", "curated", "updates", "for_you"].contains(&cache_type.as_str()) {
        return ApiError::not_found("unknown cache type").error_response();
    }

    // Moka doesn't have a direct "update" - we remove and re-insert
    state.cache.delete_key(&cache_type, &key).await;
    match cache_type.as_str() {
        "hot_books" => state.cache.set_hot_books(&key, body.value.clone()).await,
        "chapters" => state.cache.set_chapter(&key, body.value.clone()).await,
        "details" => state.cache.set_details(&key, body.value.clone()).await,
        "banners" => state.cache.set_banners(&key, body.value.clone()).await,
        "tags" => state.cache.set_tags(&key, body.value.clone()).await,
        "new_books" => state.cache.set_new_books(&key, body.value.clone()).await,
        "curated" => state.cache.set_curated(&key, body.value.clone()).await,
        "updates" => state.cache.set_updates(&key, body.value.clone()).await,
        "for_you" => state.cache.set_for_you(&key, body.value.clone()).await,
        _ => {}
    }

    HttpResponse::Ok().json(serde_json::json!({
        "cache_type": cache_type,
        "key": key,
        "value": body.value,
        "updated": true,
    }))
}

// ---------------------------------------------------------------------------
// DELETE /api/cache/{type}/{key} — 刪除某 key
// ---------------------------------------------------------------------------

#[delete("/cache/{cache_type}/{key:.*}")]
pub async fn delete_cache_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> HttpResponse {
    let (cache_type, key) = path.into_inner();

    if !["hot_books", "chapters", "details", "banners", "tags", "new_books", "curated", "updates", "for_you"].contains(&cache_type.as_str()) {
        return ApiError::not_found("unknown cache type").error_response();
    }

    state.cache.delete_key(&cache_type, &key).await;

    HttpResponse::Ok().json(serde_json::json!({
        "cache_type": cache_type,
        "key": key,
        "deleted": true,
    }))
}

// ---------------------------------------------------------------------------
// DELETE /api/cache/{type} — 清空某類型快取
// ---------------------------------------------------------------------------

#[delete("/cache/{cache_type}")]
pub async fn clear_cache_type_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<String>,
) -> HttpResponse {
    let cache_type = path.into_inner();

    if !["hot_books", "chapters", "details", "banners", "tags", "new_books", "curated", "updates", "for_you"].contains(&cache_type.as_str()) {
        return ApiError::not_found("unknown cache type").error_response();
    }

    state.cache.clear_cache_type(&cache_type).await;

    HttpResponse::Ok().json(serde_json::json!({
        "cache_type": cache_type,
        "cleared": true,
    }))
}

// ---------------------------------------------------------------------------
// DELETE /api/cache — 清空所有快取
// ---------------------------------------------------------------------------

#[delete("/cache")]
pub async fn clear_all_cache_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
) -> HttpResponse {
    state.cache.clear_all_caches().await;

    HttpResponse::Ok().json(serde_json::json!({
        "cleared": true,
    }))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    // 較具體的路由先註冊，避免被通用路由攔截
    cfg.service(get_cache_handler);
    cfg.service(update_cache_handler);
    cfg.service(delete_cache_handler);
    cfg.service(clear_cache_type_handler);
    cfg.service(clear_all_cache_handler);
    cfg.service(list_cache_handler);
}
