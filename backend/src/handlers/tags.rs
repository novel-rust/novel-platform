//! 標籤 API（書籍可選多選標籤，分組管理）
//!
//! - `GET /api/tags` — 全部標籤（依分組排序）
//! - `POST /api/tags` — 新增標籤（受保護）
//! - `PUT /api/tags/:id` — 編輯標籤（受保護）
//! - `DELETE /api/tags/:id` — 刪除標籤（受保護，連帶刪除關聯）
//! - `GET /api/books/:id/tags` — 書籍標籤列表
//! - `PUT /api/books/:id/tags` — 全量取代書籍標籤（受保護，body: `{tag_ids: [...]}`）
//!
//! 錯誤回傳一律使用 `ApiError`（E-02 統一 `{error, message}` 形狀）。

use actix_web::{delete, get, post, put, web, HttpResponse};
use actix_web::error::ResponseError;
use serde::Deserialize;

use crate::db::{
    create_tag, delete_tag, get_book_by_id, list_book_tags, list_enabled_tags, list_featured_tags,
    list_tags, set_book_tags, update_tag, update_tag_enabled, update_tag_featured,
    update_tag_groups_sort, update_tags_sort,
};
use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::AppState;

#[derive(Debug, Deserialize)]
struct CreateTagRequest {
    name: String,
    group_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UpdateTagRequest {
    name: Option<String>,
    group_name: Option<String>,
    is_featured: Option<bool>,
    is_enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct SetBookTagsRequest {
    tag_ids: Vec<i32>,
}

// ---------------------------------------------------------------------------
// GET /api/tags
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ListTagsQuery {
    enabled_only: Option<bool>,
}

#[get("/tags")]
async fn list_tags_handler(
    state: web::Data<AppState>,
    query: web::Query<ListTagsQuery>,
) -> HttpResponse {
    let enabled_only = query.enabled_only.unwrap_or(false);
    match list_tags(&state.db, enabled_only).await {
        Ok(tags) => HttpResponse::Ok().json(tags),
        Err(e) => {
            log::error!("list_tags failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// POST /api/tags（受保護）
// ---------------------------------------------------------------------------

#[post("/tags")]
async fn create_tag_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<CreateTagRequest>,
) -> HttpResponse {
    let name = body.name.trim();
    if name.is_empty() {
        return ApiError::bad_request("name is required").error_response();
    }
    let group_name = body.group_name.as_deref().unwrap_or("其他").trim();
    let group_name = if group_name.is_empty() { "其他" } else { group_name };

    match create_tag(&state.db, name, group_name).await {
        Ok(tag) => HttpResponse::Created().json(tag),
        Err(e) => {
            log::error!("create_tag failed: {}", e);
            if e.to_string().contains("UNIQUE") {
                ApiError::conflict("tag name already exists").error_response()
            } else {
                ApiError::from(e).error_response()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/tags/:id（受保護）
// ---------------------------------------------------------------------------

#[put("/tags/{id}")]
async fn update_tag_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: web::Json<UpdateTagRequest>,
) -> HttpResponse {
    let id = path.into_inner();
    if let Some(name) = body.name.as_deref() {
        if name.trim().is_empty() {
            return ApiError::bad_request("name must not be empty").error_response();
        }
    }
    // 如果提供了 is_featured，單獨更新
    if let Some(featured) = body.is_featured {
        match update_tag_featured(&state.db, id, featured).await {
            Ok(tag) => return HttpResponse::Ok().json(tag),
            Err(sqlx::Error::RowNotFound) => {
                return ApiError::not_found("tag not found").error_response()
            }
            Err(e) => {
                log::error!("update_tag_featured failed: {}", e);
                return ApiError::from(e).error_response();
            }
        }
    }

    // 如果提供了 is_enabled，單獨更新
    if let Some(enabled) = body.is_enabled {
        match update_tag_enabled(&state.db, id, enabled).await {
            Ok(tag) => return HttpResponse::Ok().json(tag),
            Err(sqlx::Error::RowNotFound) => {
                return ApiError::not_found("tag not found").error_response()
            }
            Err(e) => {
                log::error!("update_tag_enabled failed: {}", e);
                return ApiError::from(e).error_response();
            }
        }
    }

    match update_tag(
        &state.db,
        id,
        body.name.as_deref().map(|n| n.trim()),
        body.group_name.as_deref().map(|g| g.trim()),
    )
    .await
    {
        Ok(tag) => HttpResponse::Ok().json(tag),
        Err(sqlx::Error::RowNotFound) => ApiError::not_found("tag not found").error_response(),
        Err(e) => {
            log::error!("update_tag failed: {}", e);
            if e.to_string().contains("UNIQUE") {
                ApiError::conflict("tag name already exists").error_response()
            } else {
                ApiError::from(e).error_response()
            }
        }
    }
}

// ---------------------------------------------------------------------------
// DELETE /api/tags/:id（受保護）
// ---------------------------------------------------------------------------

#[delete("/tags/{id}")]
async fn delete_tag_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let id = path.into_inner();
    match delete_tag(&state.db, id).await {
        Ok(true) => HttpResponse::Ok().json(serde_json::json!({
            "deleted": true,
            "id": id,
        })),
        Ok(false) => ApiError::not_found("tag not found").error_response(),
        Err(e) => {
            log::error!("delete_tag failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// GET /api/books/:id/tags
// ---------------------------------------------------------------------------

#[get("/books/{book_id}/tags")]
async fn list_book_tags_handler(
    state: web::Data<AppState>,
    path: web::Path<i32>,
) -> HttpResponse {
    let book_id = path.into_inner();
    match get_book_by_id(&state.db, book_id).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            return ApiError::not_found("book not found").error_response();
        }
        Err(e) => {
            log::error!("get_book failed: {}", e);
            return ApiError::from(e).error_response();
        }
    }
    match list_book_tags(&state.db, book_id).await {
        Ok(tags) => HttpResponse::Ok().json(tags),
        Err(e) => {
            log::error!("list_book_tags failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/books/:id/tags（受保護，全量取代）
// ---------------------------------------------------------------------------

#[put("/books/{book_id}/tags")]
async fn set_book_tags_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<i32>,
    body: web::Json<SetBookTagsRequest>,
) -> HttpResponse {
    let book_id = path.into_inner();
    match get_book_by_id(&state.db, book_id).await {
        Ok(Some(_)) => {}
        Ok(None) => {
            return ApiError::not_found("book not found").error_response();
        }
        Err(e) => {
            log::error!("get_book failed: {}", e);
            return ApiError::from(e).error_response();
        }
    }

    // 去重
    let mut tag_ids = body.tag_ids.clone();
    tag_ids.sort_unstable();
    tag_ids.dedup();

    match set_book_tags(&state.db, book_id, &tag_ids).await {
        Ok(tags) => HttpResponse::Ok().json(tags),
        Err(e) => {
            log::error!("set_book_tags failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/tags/groups/sort（受保護，批次更新分組排序）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct UpdateTagGroupsSortRequest {
    groups: Vec<TagGroupSort>,
}

#[derive(Debug, Deserialize)]
struct TagGroupSort {
    group_name: String,
    sort_order: i32,
}

#[put("/tags/groups/sort")]
async fn update_tag_groups_sort_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<UpdateTagGroupsSortRequest>,
) -> HttpResponse {
    let groups: Vec<(String, i32)> = body
        .groups
        .iter()
        .map(|g| (g.group_name.clone(), g.sort_order))
        .collect();

    match update_tag_groups_sort(&state.db, &groups).await {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({
            "updated": true,
            "count": groups.len(),
        })),
        Err(e) => {
            log::error!("update_tag_groups_sort failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// PUT /api/tags/sort（受保護，批次更新標籤排序）
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct UpdateTagsSortRequest {
    tags: Vec<TagSort>,
}

#[derive(Debug, Deserialize)]
struct TagSort {
    id: i32,
    sort_order: i32,
}

#[put("/tags/sort")]
async fn update_tags_sort_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<UpdateTagsSortRequest>,
) -> HttpResponse {
    let tags: Vec<(i32, i32)> = body.tags.iter().map(|t| (t.id, t.sort_order)).collect();

    match update_tags_sort(&state.db, &tags).await {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({
            "updated": true,
            "count": tags.len(),
        })),
        Err(e) => {
            log::error!("update_tags_sort failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// POST /api/tags/generate-cache（受保護，一鍵生成精選標籤與已啟用標籤到 Redb + Moka）
// ---------------------------------------------------------------------------

#[post("/tags/generate-cache")]
async fn generate_tags_cache_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
) -> HttpResponse {
    // 1. 查詢精選標籤（is_featured = 1）→ [{id, name}]
    let featured = match list_featured_tags(&state.db).await {
        Ok(v) => v,
        Err(e) => {
            log::error!("list_featured_tags failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 2. 查詢全部已啟用標籤（is_enabled = 1）→ [{id, name, group_name}]
    let enabled = match list_enabled_tags(&state.db).await {
        Ok(v) => v,
        Err(e) => {
            log::error!("list_enabled_tags failed: {}", e);
            return ApiError::from(e).error_response();
        }
    };

    // 3. 組裝 JSON
    let featured_json: Vec<serde_json::Value> = featured
        .iter()
        .map(|(id, name)| serde_json::json!({"id": id, "name": name}))
        .collect();
    let enabled_json: Vec<serde_json::Value> = enabled
        .iter()
        .map(|(id, name, group_name)| {
            serde_json::json!({"id": id, "name": name, "group_name": group_name})
        })
        .collect();

    let featured_str = serde_json::to_string(&featured_json).unwrap_or_default();
    let enabled_str = serde_json::to_string(&enabled_json).unwrap_or_default();

    // 4. 寫入 Redb (tags table)
    let repos = crate::kv::KvRepos::new(&state.redb);
    if let Err(e) = repos.tags.set_tags_cache("tags:featured", &featured_str) {
        log::error!("redb set tags:featured failed: {}", e);
    }
    if let Err(e) = repos.tags.set_tags_cache("tags:enabled", &enabled_str) {
        log::error!("redb set tags:enabled failed: {}", e);
    }

    // 5. 寫入 Moka
    state.cache.set_tags("tags:featured", featured_str).await;
    state.cache.set_tags("tags:enabled", enabled_str).await;

    HttpResponse::Ok().json(serde_json::json!({
        "featured_count": featured.len(),
        "enabled_count": enabled.len(),
        "generated": true,
    }))
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    // 較具體的路由先註冊，避免被 /tags/{id} 攔截
    cfg.service(generate_tags_cache_handler)
        .service(update_tag_groups_sort_handler)
        .service(update_tags_sort_handler)
        .service(list_tags_handler)
        .service(create_tag_handler)
        .service(update_tag_handler)
        .service(delete_tag_handler)
        .service(list_book_tags_handler)
        .service(set_book_tags_handler);
}
