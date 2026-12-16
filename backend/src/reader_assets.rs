//! 讀者前台靜態檔嵌入
//!
//! 使用 `rust-embed` 將 Svelte 讀者前台（`frontend-web/build/`）打包進後端
//! 二進制，實現單一執行檔部署（Phase D）。
//!
//! 路由行為：
//! - `/`、`/detail/123`、`/chapter/123/4` 等非檔案路徑 → `index.html`（SPA fallback）
//! - `/assets/*.js|css` 等檔案 → 直接回傳；找不到時 **404**（不回 HTML，
//!   避免瀏覽器把 HTML 當 JS 解析而白屏）
//! - `/mockServiceWorker.js`、`/placeholder-cover.svg` 等 `public/` 資源 → 直接回傳
//!
//! 快取策略：
//! - `/assets/*`（Vite 產物帶內容雜湊）→ `max-age=31536000, immutable`
//! - 其他（含 `index.html`）→ `no-cache`，確保改版後立即拿到新入口

use actix_web::{http::header, HttpRequest, HttpResponse};
use rust_embed::RustEmbed;

/// 嵌入式讀者前台靜態檔（`frontend-web/build/`）
#[derive(RustEmbed)]
#[folder = "../frontend-web/build"]
pub struct ReaderAssets;

/// 需以 404 處理的「資源檔」副檔名；其餘路徑視為 SPA 路由。
const ASSET_EXTENSIONS: &[&str] = &[
    "js", "mjs", "css", "svg", "png", "jpg", "jpeg", "gif", "ico", "webp", "avif", "woff",
    "woff2", "ttf", "eot", "map", "wasm", "json", "txt", "webmanifest",
];

fn is_asset_path(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ASSET_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn respond_with_file(path: &str, data: Vec<u8>) -> HttpResponse {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let content_type = if mime == mime_guess::mime::TEXT_HTML {
        "text/html; charset=utf-8".to_string()
    } else {
        mime.as_ref().to_string()
    };
    let cache_control = if path.starts_with("assets/") || path.starts_with("_app/immutable/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };

    HttpResponse::Ok()
        .content_type(content_type)
        .insert_header((header::CACHE_CONTROL, cache_control))
        .body(data)
}

/// 託管嵌入式讀者前台（SPA）。
pub async fn serve_reader(req: HttpRequest) -> HttpResponse {
    let requested = req.path().trim_start_matches('/');
    let file_path = if requested.is_empty() {
        "index.html"
    } else {
        requested
    };

    if let Some(file) = ReaderAssets::get(file_path) {
        return respond_with_file(file_path, file.data.into_owned());
    }

    // 資源檔缺失時直接 404（舊雜湊快取、建置不完整等問題可立即看出）
    if is_asset_path(file_path) {
        return HttpResponse::NotFound().body("Reader asset not found");
    }

    // 其餘路徑 fallback 到 index.html（SPA 路由）
    match ReaderAssets::get("index.html") {
        Some(file) => respond_with_file("index.html", file.data.into_owned()),
        None => HttpResponse::NotFound().body("Reader frontend not built"),
    }
}
