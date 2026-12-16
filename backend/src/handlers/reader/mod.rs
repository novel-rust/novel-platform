//! 讀者端公開 API
//!
//! 目前涵蓋：
//! - `GET /api/reader/books` — 書庫列表（標籤／狀態／排序／分頁）
//! - `GET /api/reader/tags` — 精選標籤或分組標籤
//!
//! 後續（見 docs/READER_MIGRATION_PLAN.md）：
//! home / books/{id} / catalogue / chapters / related / search / rankings / curated / updates

pub mod auth;
pub mod books;
pub mod content;
pub mod dto;
pub mod for_you;
pub mod home;
pub mod me;
pub mod rankings;
pub mod reports;
pub mod site;
pub mod stats;
pub mod tags;

use actix_web::web;

pub fn configure(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/reader")
            .configure(auth::configure)
            .configure(books::configure)
            .configure(content::configure)
            .configure(for_you::configure)
            .configure(home::configure)
            .configure(me::configure)
            .configure(rankings::configure)
            .configure(reports::configure)
            .configure(site::configure)
            .configure(stats::configure)
            .configure(tags::configure),
    );
}
