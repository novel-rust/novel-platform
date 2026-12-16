//! 後端 API 路由處理器
//!
//! 對應 tasks：API-03 先佔位，各子模組在後續任務（API-04 ~ API-11）分別實作。

use actix_web::web;
use crate::AppState;

pub mod book;
pub mod chapter;
pub mod crawl;
pub mod crawl_admin;
pub mod search;
pub mod log_admin;
pub mod error_report_admin;
pub mod message_admin;
pub mod password;
pub mod recommendation_admin;
pub mod ranking;
pub mod settings;
pub mod tags;
pub mod covers;
pub mod banners;
pub mod cache_admin;
pub mod kv_admin;
pub mod curated;
pub mod stats;
pub mod storage_admin;
pub mod auth;
pub mod auth_guard;
pub mod convert;
pub mod error;
pub mod reader;

/// 設定 API 路由（`/api` 命名空間）
pub fn configure_api_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api")
            .configure(book::configure)
            .configure(chapter::configure)
            .configure(crawl::configure)
            .configure(crawl_admin::configure)
            .configure(log_admin::configure)
            .configure(error_report_admin::configure)
            .configure(message_admin::configure)
            .configure(recommendation_admin::configure)
            .configure(search::configure)
            .configure(ranking::configure)
            .configure(stats::configure)
            .configure(settings::configure)
            .configure(tags::configure)
            .configure(covers::configure)
            .configure(banners::configure)
            .configure(cache_admin::configure)
            .configure(kv_admin::configure)
            .configure(curated::configure)
            .configure(storage_admin::configure)
            .configure(auth::configure)
            .configure(convert::configure)
            .configure(reader::configure),
    );
}
