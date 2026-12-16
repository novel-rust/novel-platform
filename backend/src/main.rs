//! novel-backend 入口：單一執行檔同時提供讀者前台、管理後台與 API。
//!
//! 本 binary 同時提供：
//! - 讀者前台（SvelteKit SPA，`frontend-web/build`）→ `rust-embed` 內嵌，SPA fallback
//! - 管理後台（React，`frontend-admin/dist`）→ `rust-embed` 內嵌，`/admin/*`
//! - API → `/api/*`、健康檢查 → `/health`
//! - 上傳檔 → `/covers`、`/banners`（`data/` 目錄）
//!
//! 路由註冊順序很重要：具體路徑（`/api`、`/admin`、`/covers`、`/banners`）
//! 必須在 `/*any` SPA fallback 之前，否則會被 fallback 攔截成 HTML。

use actix_cors::Cors;
use actix_files::Files;
use actix_web::http::header;
use actix_web::{middleware::Compress, web, App, HttpResponse, HttpServer};

use novel_backend::handlers::configure_api_routes;
use novel_backend::{health, serve_admin, serve_reader, AppState};

/// 舊版推薦投稿路徑（`POST /recommendation`）→ 新 API 的永久重導。
///
/// 308 會保留 POST 方法與 request body，讓仍快取舊 JS 的瀏覽器在重新整理前也能正常送出。
async fn legacy_recommendation_redirect() -> HttpResponse {
    HttpResponse::PermanentRedirect()
        .insert_header((header::LOCATION, "/api/reader/recommendations"))
        .finish()
}

/// 跨域設定。
///
/// 讀者與管理後台在開發時都透過 Vite 的 `/api` proxy（同源），正式部署也同源，
/// 因此預設**不允許任何跨網域來源**。若確實需要獨立網域的前端，設定
/// `CORS_ALLOWED_ORIGINS=https://admin.example.com,https://www.example.com`
/// （逗號分隔；`*` 表示允許全部，僅建議本機除錯用）。
fn cors() -> Cors {
    let configured = std::env::var("CORS_ALLOWED_ORIGINS").unwrap_or_default();
    let origins: Vec<String> = configured
        .split(',')
        .map(str::trim)
        .filter(|origin| !origin.is_empty())
        .map(str::to_string)
        .collect();

    if origins.iter().any(|origin| origin == "*") {
        return Cors::permissive();
    }

    let mut cors = Cors::default()
        .allow_any_method()
        .allow_any_header()
        .supports_credentials()
        .max_age(3600);

    if !origins.is_empty() {
        for origin in origins {
            cors = cors.allowed_origin(&origin);
        }
        return cors;
    }

    // 預設（未設定 CORS_ALLOWED_ORIGINS）只放行「同源」請求。
    //
    // Vite 產物會為 `<script type="module">` 與 `<link rel="stylesheet">` 加上
    // `crossorigin` 屬性，即使前後端同源，瀏覽器仍會帶 `Origin` header。
    // 若 CORS 中間件沒有任何 allowed origin，會把這類請求以 400 拒絕，
    // 造成讀者前台白屏。因此同源時 echo 回該 Origin，跨網域則維持拒絕。
    cors.allowed_origin_fn(|origin, req| {
        let Some(host) = req.headers().get(header::HOST).and_then(|h| h.to_str().ok()) else {
            return false;
        };
        let origin = origin.to_str().unwrap_or_default();
        origin == format!("http://{host}") || origin == format!("https://{host}")
    })
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // 先載入專案根目錄的 .env（不覆寫已存在的程序環境變數），
    // 讓 NOVEL_HOST / NOVEL_PORT / JWT_SECRET / RUST_LOG 等在初始化前生效。
    dotenvy::dotenv().ok();
    novel_backend::init_logging();

    let (host, port) = match novel_backend::config::server_bind() {
        Ok(bind) => bind,
        Err(message) => {
            eprintln!("[config] {message}");
            std::process::exit(1);
        }
    };

    let app_state = AppState::init()
        .await
        .expect("Failed to initialize AppState");
    let shutdown_state = app_state.clone();

    // 綁定 0.0.0.0 / :: 時，本機存取一律以 127.0.0.1 顯示較直觀。
    let local_host = match host.as_str() {
        "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        other => other,
    };
    println!("Novel platform listening on {host}:{port}");
    println!("  reader  → http://{local_host}:{port}/");
    println!("  admin   → http://{local_host}:{port}/admin");
    println!("  api     → http://{local_host}:{port}/api");


    let server_future = HttpServer::new(move || {
        App::new()
            .app_data(web::Data::new(app_state.clone()))
            .wrap(cors())
            .wrap(Compress::default())
            // 1. 健康檢查
            .service(health)
            // 2. API（`/api/*`）
            .configure(configure_api_routes)
            // 3. 管理後台（rust-embed）：`/admin` → index.html，`/admin/*` → SPA fallback
            .route("/admin", web::get().to(serve_admin))
            .route("/admin/{path:.*}", web::get().to(serve_admin))
            // 4. 上傳的封面與輪播圖（執行目錄相對路徑）
            .service(Files::new("/covers", "data/covers"))
            .service(Files::new("/banners", "data/banners"))
            // 4.1 舊版推薦投稿路徑相容（快取中的舊前端仍會 POST /recommendation）
            .route(
                "/recommendation",
                web::post().to(legacy_recommendation_redirect),
            )
            // 5. 讀者前台（rust-embed）：`/`、`/assets/*`、SPA fallback（必須最後）
            .route("/", web::get().to(serve_reader))
            .route("/{path:.*}", web::get().to(serve_reader))
    })
    .bind((host.as_str(), port))?
    .run();
    tokio::pin!(server_future);

    // 監聽進程終止信號（SIGINT / SIGTERM），用於優雅停機保底。
    let shutdown_signal = async {
        tokio::signal::ctrl_c().await.expect("failed to install Ctrl+C handler");
    };
    #[cfg(unix)]
    let sigterm = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to install SIGTERM handler")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let sigterm = std::future::pending::<()>();

    tokio::select! {
        res = &mut server_future => {
            if let Err(e) = res {
                eprintln!("Server exited with error: {e}");
            }
        }
        _ = shutdown_signal => {}
        _ = sigterm => {}
    }

    // 優雅停機保底：在服務退出前，強制將非空的 StatDelta 全數寫入 SQLite。
    println!("Shutting down, flushing statistics...");
    shutdown_state.stats.shutdown(&shutdown_state.db).await;
    println!("Statistics flushed, goodbye.");

    Ok(())
}
