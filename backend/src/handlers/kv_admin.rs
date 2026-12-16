//! Redb KV 管理 API（後台管理）
//!
//! 提供 Redb 四張表（rankings、latest_updates、hot_cache、tags）的管理功能：
//! - 列出所有 key/value（支援 `table=all` 合併、分頁與 key 搜尋）
//! - 修改（更新）value
//! - 刪除 key
//! - 清空整張表

use actix_web::{delete, get, put, web, HttpResponse};
use actix_web::ResponseError;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::handlers::auth_guard::AuthUser;
use crate::handlers::error::ApiError;
use crate::kv::KvRepos;
use crate::AppState;

// ---------------------------------------------------------------------------
// GET /api/kv/{table} — 列出某張表（或全部表）的 key/value（支援分頁與 key 搜尋）
// ---------------------------------------------------------------------------

/// 可用的 KV 表名（固定順序，供 `table=all` 合併時保持穩定）
const KV_TABLES: [&str; 4] = ["rankings", "latest_updates", "hot_cache", "tags"];

#[derive(Debug, Serialize)]
pub struct KvEntry {
    /// 所屬表名（`table=all` 時用於區分來源）
    pub table: String,
    pub key: String,
    pub value: String,
}

#[derive(Debug, Serialize)]
pub struct KvTableResponse {
    pub table: String,
    pub entries: Vec<KvEntry>,
    pub count: usize,
    pub total: usize,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug, Deserialize)]
pub struct ListKvQuery {
    limit: Option<usize>,
    offset: Option<usize>,
    /// 依 key 名稱模糊搜尋（不分大小寫）
    search: Option<String>,
}

/// 取得指定表的全部 key/value
fn all_entries_for_table(
    repos: &KvRepos<'_>,
    table: &str,
) -> Result<Vec<(String, String)>, Box<dyn std::error::Error + Send + Sync>> {
    match table {
        "rankings" => repos.rankings.list_all_ranks(),
        "latest_updates" => repos.latest_updates.list_all_latest_updates(),
        "hot_cache" => repos.hot_cache.list_all_hot_cache(),
        "tags" => repos.tags.list_all_tags_cache(),
        _ => Ok(Vec::new()),
    }
}

#[get("/kv/{table}")]
pub async fn list_kv_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<String>,
    query: web::Query<ListKvQuery>,
) -> HttpResponse {
    let table = path.into_inner();
    let repos = KvRepos::new(&state.redb);

    let limit = query.limit.unwrap_or(50).clamp(1, 500);
    let offset = query.offset.unwrap_or(0);
    let search = query
        .search
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_lowercase();

    let tables: Vec<&str> = if table == "all" {
        KV_TABLES.to_vec()
    } else if KV_TABLES.contains(&table.as_str()) {
        vec![table.as_str()]
    } else {
        return ApiError::not_found("unknown table").error_response();
    };

    let mut all: Vec<KvEntry> = Vec::new();
    for t in tables {
        let items = match all_entries_for_table(&repos, t) {
            Ok(v) => v,
            Err(e) => {
                log::error!("list kv table {} failed: {}", t, e);
                return ApiError::internal_error("failed to list kv table").error_response();
            }
        };
        for (key, value) in items {
            if !search.is_empty() && !key.to_lowercase().contains(&search) {
                continue;
            }
            all.push(KvEntry {
                table: t.to_string(),
                key,
                value,
            });
        }
    }

    let total = all.len();
    let entries: Vec<KvEntry> = all.into_iter().skip(offset).take(limit).collect();
    let count = entries.len();
    HttpResponse::Ok().json(KvTableResponse {
        table,
        entries,
        count,
        total,
        limit,
        offset,
    })
}

// ---------------------------------------------------------------------------
// PUT /api/kv/{table}/{key} — 修改某 key 的 value
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct UpdateKvRequest {
    pub value: String,
}

#[put("/kv/{table}/{key:.*}")]
pub async fn update_kv_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
    body: web::Json<UpdateKvRequest>,
) -> HttpResponse {
    let (table, key) = path.into_inner();
    let repos = KvRepos::new(&state.redb);

    let result = match table.as_str() {
        "rankings" => repos.rankings.set_rank(&key, &body.value),
        "latest_updates" => repos.latest_updates.set_latest_update(&key, &body.value),
        "hot_cache" => repos.hot_cache.set_hot_cache(&key, &body.value),
        "tags" => repos.tags.set_tags_cache(&key, &body.value),
        _ => return ApiError::not_found("unknown table").error_response(),
    };

    match result {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({
            "table": table,
            "key": key,
            "value": body.value,
            "updated": true,
        })),
        Err(e) => {
            log::error!("update_kv failed: {}", e);
            ApiError::internal_error("failed to update kv entry").error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// DELETE /api/kv/{table}/{key} — 刪除某 key
// ---------------------------------------------------------------------------

#[delete("/kv/{table}/{key:.*}")]
pub async fn delete_kv_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<(String, String)>,
) -> HttpResponse {
    let (table, key) = path.into_inner();
    let repos = KvRepos::new(&state.redb);

    let result = match table.as_str() {
        "rankings" => repos.rankings.remove_rank(&key),
        "latest_updates" => repos.latest_updates.remove_latest_update(&key),
        "hot_cache" => repos.hot_cache.remove_hot_cache(&key),
        "tags" => repos.tags.remove_tags_cache(&key),
        _ => return ApiError::not_found("unknown table").error_response(),
    };

    match result {
        Ok(()) => HttpResponse::Ok().json(serde_json::json!({
            "table": table,
            "key": key,
            "deleted": true,
        })),
        Err(e) => {
            log::error!("delete_kv failed: {}", e);
            ApiError::internal_error("failed to delete kv entry").error_response()
        }
    }
}

// ---------------------------------------------------------------------------
// DELETE /api/kv/{table} — 清空整張表
// ---------------------------------------------------------------------------

#[delete("/kv/{table}")]
pub async fn clear_kv_table_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    path: web::Path<String>,
) -> HttpResponse {
    let table = path.into_inner();
    let repos = KvRepos::new(&state.redb);

    let entries = match table.as_str() {
        "rankings" => repos.rankings.list_all_ranks(),
        "latest_updates" => repos.latest_updates.list_all_latest_updates(),
        "hot_cache" => repos.hot_cache.list_all_hot_cache(),
        "tags" => repos.tags.list_all_tags_cache(),
        _ => return ApiError::not_found("unknown table").error_response(),
    };

    match entries {
        Ok(items) => {
            for (key, _) in items {
                let result = match table.as_str() {
                    "rankings" => repos.rankings.remove_rank(&key),
                    "latest_updates" => repos.latest_updates.remove_latest_update(&key),
                    "hot_cache" => repos.hot_cache.remove_hot_cache(&key),
                    "tags" => repos.tags.remove_tags_cache(&key),
                    _ => return ApiError::not_found("unknown table").error_response(),
                };
                if let Err(e) = result {
                    log::error!("clear_kv_table remove failed: {}", e);
                }
            }
            HttpResponse::Ok().json(serde_json::json!({
                "table": table,
                "cleared": true,
            }))
        }
        Err(e) => {
            log::error!("clear_kv_table list failed: {}", e);
            ApiError::internal_error("failed to list kv entries").error_response()
        }
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    // 較具體的路由先註冊
    cfg.service(update_kv_handler);
    cfg.service(delete_kv_handler);
    cfg.service(clear_kv_table_handler);
    cfg.service(list_kv_handler);
}
