//! `GET /api/reader/tags` — 精選標籤 / 分組標籤

use actix_web::error::ResponseError;
use actix_web::{get, web, HttpResponse};
use serde::Deserialize;
use serde_json;

use crate::db::list_public_tags;
use crate::handlers::error::ApiError;
use crate::handlers::reader::dto::{TagDto, TagGroupDto};
use crate::kv::KvRepos;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ListTagsQuery {
    /// 只回傳精選標籤
    pub featured: Option<bool>,
    /// 依 group_name 分組回傳
    pub grouped: Option<bool>,
}

#[get("/tags")]
async fn list_tags_handler(
    state: web::Data<AppState>,
    query: web::Query<ListTagsQuery>,
) -> HttpResponse {
    let featured_only = query.featured.unwrap_or(false);
    let grouped = query.grouped.unwrap_or(false);

    // 標籤快取：Moka → Redb KV → SQLite；命中回傳，未命中寫回 Moka + KV，快取不設過期時間。
    let cache_key = format!(
        "reader:tags:featured:{}:grouped:{}",
        featured_only, grouped
    );

    // 1. 先查 Moka 快取（無過期時間）
    if let Some(cached) = state.cache.get_tags(&cache_key).await {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&cached) {
            return HttpResponse::Ok().json(value);
        }
    }

    // 2. Moka 未命中，查 Redb KV 快取
    let repos = KvRepos::new(&state.redb);
    if let Ok(Some(cached)) = repos.tags.get_tags_cache(&cache_key) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&cached) {
            // 回填 Moka 快取
            let _ = state.cache.set_tags(&cache_key, cached.clone()).await;
            return HttpResponse::Ok().json(value);
        }
    }

    // 3. KV 亦未命中，查 SQLite 並回填快取
    match list_public_tags(&state.db, featured_only).await {
        Ok(rows) => {
            let value: serde_json::Value = if !grouped {
                let tags: Vec<TagDto> = rows.into_iter().map(TagDto::from).collect();
                serde_json::to_value(tags).unwrap_or_default()
            } else {
                let mut groups: Vec<TagGroupDto> = Vec::new();
                for tag in rows.into_iter().map(TagDto::from) {
                    match groups.last_mut() {
                        Some(group) if group.name == tag.group_name => group.tags.push(tag),
                        _ => groups.push(TagGroupDto {
                            name: tag.group_name.clone(),
                            tags: vec![tag],
                        }),
                    }
                }
                serde_json::to_value(groups).unwrap_or_default()
            };

            // 回填 Moka 快取（無過期時間）
            let json_str = serde_json::to_string(&value).unwrap_or_default();
            let _ = state.cache.set_tags(&cache_key, json_str.clone()).await;
            // 回填 Redb KV 快取
            let _ = repos.tags.set_tags_cache(&cache_key, &json_str);

            HttpResponse::Ok().json(value)
        }
        Err(e) => {
            log::error!("list_public_tags failed: {}", e);
            ApiError::from(e).error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(list_tags_handler);
}
