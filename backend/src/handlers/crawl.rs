//! POST /api/admin/crawl — 接收爬蟲任務，立即回 202 Accepted
//! Sidecar Slow Path 為 Phase 3 可選項，此處僅啟用 Fast Path。

use crate::crawler::CrawlTask;
use crate::handlers::auth_guard::AuthUser;
use crate::AppState;
use actix_web::{web, HttpResponse, Responder};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct CrawlRequest {
    pub book_id: u64,
    pub chapter_index: u32,
    pub target_url: String,
    pub content_selector: String,
    /// 是否改走外部 Sidecar 渲染通道
    #[serde(default)]
    pub use_sidecar: bool,
    /// 是否允許覆寫已有正文的章節（預設 false）
    #[serde(default)]
    pub overwrite: bool,
}

pub async fn crawl_handler(
    _user: AuthUser,
    state: web::Data<AppState>,
    body: web::Json<CrawlRequest>,
) -> impl Responder {
    let task = CrawlTask {
        book_id: body.book_id,
        chapter_index: body.chapter_index,
        target_url: body.target_url.clone(),
        content_selector: body.content_selector.clone(),
        crawl_book_id: None,
        use_sidecar: body.use_sidecar,
        referer: None,
        task_type: "chapter".to_string(),
        list_selector: None,
        list_url: None,
        title_selector: None,
        chapter_title: None,
        overwrite: body.overwrite,
        start_chapter_num: None,
    };

    match state.crawler_manager.submit(task).await {
        Ok(task_id) => HttpResponse::Accepted().json(serde_json::json!({ "task_id": task_id })),
        Err(e) => HttpResponse::ServiceUnavailable().body(format!("爬蟲佇列滿或已關閉: {e}")),
    }
}

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(web::resource("/crawl").route(web::post().to(crawl_handler)));
}
