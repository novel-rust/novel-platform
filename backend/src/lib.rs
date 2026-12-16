//! novel-backend library crate
//!
//! A-01：將原本只存在於 bin（`main.rs`）的後端模組提升為 library，
//! 供後續 A-02（frontend 依賴 backend lib）與 A-03/A-04（統一入口）使用。
//!
//! 公開介面：
//! - [`AppState`]：Actix-web 共享狀態（SQLite pool、Redb、Moka 快取、NovelStorage）
//! - [`db::init_sqlite`]：SQLite 初始化（含 PRAGMA 與遷移）
//! - [`kv::init_redb`]：Redb 初始化
//! - [`cache::CacheManager`]：Moka 快取管理器
//! - [`storage::NovelStorage`]：小說文本儲存引擎
//! - [`handlers::configure_api_routes`]：`/api` 路由註冊
//! - [`admin_assets::AdminAssets`]：rust-embed 嵌入的管理後台靜態檔
//! - [`reader_assets::ReaderAssets`]：rust-embed 嵌入的讀者前台靜態檔

pub mod admin_assets;
pub mod cache;
pub mod config;
pub mod content_auditor;
pub mod crawler;
pub mod db;
pub mod handlers;
pub mod logging;
pub mod kv;
pub mod reader_assets;
pub mod recommendation;
pub mod search_trends;
pub mod stats;
pub mod storage;

use std::sync::{Arc, RwLock};

use actix_web::{get, web, HttpRequest, HttpResponse, Responder};

use crate::admin_assets::AdminAssets;
use crate::cache::CacheManager;
use crate::config::AppConfig;
use crate::crawler::locale::TwLocalizer;
use crate::crawler::CrawlerManager;
use crate::crawler::scheduler::{Scheduler, SCHEDULER_ENABLED_KEY};
use crate::crawler::sidecar::{
    SIDECAR_PROXY_ENABLED_KEY, SIDECAR_PROXY_URL_KEY,
};
use crate::kv::RedbStore;
use crate::stats::StatsManager;
use crate::storage::rebuild::RebuildState;
use crate::storage::NovelStorage;

/// Actix-web 共享狀態，以 `web::Data<AppState>` 注入各 handler。
#[derive(Clone)]
pub struct AppState {
    pub db: sqlx::sqlite::SqlitePool,
    pub redb: RedbStore,
    pub cache: CacheManager,
    pub storage: Arc<NovelStorage>,
    pub crawler_manager: CrawlerManager,
    pub scheduler: Arc<Scheduler>,
    /// 執行期配置（`data/config.toml`，熱重載後會更新此內容）
    pub config: Arc<RwLock<AppConfig>>,
    pub config_path: std::path::PathBuf,
    /// `book.dat` 重建狀態（背景任務與進度輪詢共用）
    pub rebuild: Arc<RebuildState>,
    /// 多維度書籍統計引擎（時間桶 + 記憶體增量 + 惰性刷盤）
    pub stats: StatsManager,
}

impl AppState {
    /// 以預設路徑初始化四者（SQLite / Redb / Moka / NovelStorage）。
    ///
    /// 預設路徑（相對執行目錄，行為與原 `backend/src/main.rs` 一致）：
    /// `data/novel.db`、`data/redb_db`、`data/novel_storage/book.dat`、`data/zstd_dict.bin`。
    pub async fn init() -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Self::init_with_paths(
            "data/novel.db",
            "data/redb_db",
            "data/novel_storage/book.dat",
            "data/zstd_dict.bin",
        )
        .await
    }

    /// 以指定路徑初始化四者；缺失 `book.dat` 時建立空結構佔位（與原行為一致）。
    pub async fn init_with_paths(
        db_path: &str,
        redb_path: &str,
        dat_path: &str,
        dict_path: &str,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let db = crate::db::init_sqlite(db_path).await?;
        println!("[AppState] SQLite initialized: {db_path}");

        // 上次程序執行中斷時，queued/running 任務不會再被處理，統一標記失敗
        match crate::db::repository::fail_stale_crawl_tasks(&db).await {
            Ok(0) => {}
            Ok(count) => println!("[AppState] marked {count} stale crawl tasks as failed"),
            Err(err) => eprintln!("[AppState] failed to mark stale crawl tasks: {err}"),
        }

        // 載入後台設定的外部 Sidecar 位址（若有且非空；否則沿用環境變數/預設）
        if let Ok(Some(url)) =
            crate::db::repository::get_setting(&db, crate::crawler::fetcher::SIDECAR_SETTING_KEY)
                .await
        {
            let url = url.trim();
            if !url.is_empty() {
                crate::crawler::fetcher::set_sidecar_base(url);
            }
        }

        // 載入 Sidecar 熔斷設定（未設定時沿用程式內預設值）
        let sidecar_state = crate::crawler::sidecar::SidecarState::global();

        if let Ok(Some(value)) =
            crate::db::repository::get_setting(&db, crate::crawler::sidecar::SIDECAR_ENABLED_KEY)
                .await
        {
            let enabled = !matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "0" | "false" | "off"
            );
            sidecar_state.set_enabled(enabled);
        }

        if let Ok(Some(value)) = crate::db::repository::get_setting(
            &db,
            crate::crawler::sidecar::SIDECAR_FAILURE_THRESHOLD_KEY,
        )
        .await
        {
            if let Ok(threshold) = value.trim().parse::<u32>() {
                sidecar_state.set_failure_threshold(threshold);
            }
        }

        if let Ok(Some(value)) =
            crate::db::repository::get_setting(&db, crate::crawler::sidecar::SIDECAR_COOLDOWN_KEY)
                .await
        {
            if let Ok(secs) = value.trim().parse::<u64>() {
                sidecar_state.set_cooldown_secs(secs);
            }
        }

        // 啟動時立即探活一次，之後每 30 秒更新 Sidecar 狀態
        crate::crawler::sidecar::spawn_health_monitor();

        let redb = crate::kv::init_redb(redb_path).await?;
        println!("[AppState] Redb initialized: {redb_path}");

        // 執行期配置（章節快取雙重上限）
        let config_path = crate::config::config_path_for(std::path::Path::new(db_path));
        let app_config = crate::config::load_or_create(&config_path)?;
        let cache = CacheManager::new();
        cache.apply_chapter_limits(
            app_config.cache.chapter.max_entries,
            app_config.cache.chapter.max_bytes,
        );
        println!("[AppState] Moka cache initialized");

        // 上次重建若中斷，先依 journal 回滾/前滾，再建立 mmap
        crate::storage::rebuild::recover_interrupted_rebuild(std::path::Path::new(dat_path));

        let idx_path = std::path::Path::new(dat_path)
            .with_file_name("book.idx")
            .to_string_lossy()
            .to_string();

        let storage = match std::fs::metadata(dat_path) {
            Ok(_) => Arc::new(NovelStorage::new(dat_path, dict_path, &idx_path)?),
            Err(_) => {
                log::warn!("{dat_path} not found, storage engine disabled");
                if let Some(parent) = std::path::Path::new(dat_path).parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::File::create(dat_path)?;
                std::fs::File::create(dict_path)?;
                Arc::new(NovelStorage::new(dat_path, dict_path, &idx_path)?)
            }
        };
        println!("[AppState] NovelStorage initialized: {dat_path} (index: {idx_path})");

        // 初始化純 Rust 本地化器（ferrous-opencc，字典嵌入二進制）
        let localizer = Arc::new(TwLocalizer::new()?);

        // 載入後台設定的爬取並發數（預設 8）
        let crawler_concurrency = crate::db::repository::get_setting(
            &db,
            crate::crawler::CRAWLER_CONCURRENCY_KEY,
        )
        .await
        .ok()
        .flatten()
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(crate::crawler::DEFAULT_CRAWLER_CONCURRENCY);

        let crawler_manager = CrawlerManager::new(
            crawler_concurrency,
            localizer.clone(),
            storage.clone(),
            db.clone(),
        );

        // 初始化批次爬取器（book session：一次多章）
        let batch_crawler = Arc::new(crate::crawler::batch::BatchCrawler::new(
            Arc::new(crawler_manager.clone()),
            db.clone(),
            localizer.clone(),
            storage.clone(),
        ));

        // 初始化自動排程器（C 方案：獨立服務，可開關）
        let scheduler = Arc::new(Scheduler::new(batch_crawler, db.clone()));

        // 載入排程器開關設定（預設關閉）
        if let Ok(Some(value)) =
            crate::db::repository::get_setting(&db, SCHEDULER_ENABLED_KEY).await
        {
            let enabled = !matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "0" | "false" | "off"
            );
            scheduler.set_enabled(enabled);
            log::info!("[Scheduler] 載入開關設定: enabled={enabled}");
        }

        // 啟動背景掃描循環（每 60 秒掃描一次到期配置）
        let scheduler_clone = scheduler.clone();
        tokio::spawn(async move {
            scheduler_clone.spawn_scan_loop().await;
        });

        // 載入 Sidecar 代理設定（預設關閉、直連）
        let sidecar_state = crate::crawler::sidecar::SidecarState::global();

        if let Ok(Some(value)) =
            crate::db::repository::get_setting(&db, SIDECAR_PROXY_URL_KEY).await
        {
            let trimmed = value.trim();
            sidecar_state.set_proxy_url(Some(trimmed));
            log::info!("[Sidecar] 載入代理 URL: {}", trimmed);
        }

        if let Ok(Some(value)) =
            crate::db::repository::get_setting(&db, SIDECAR_PROXY_ENABLED_KEY).await
        {
            let enabled = !matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "0" | "false" | "off"
            );
            sidecar_state.set_proxy_enabled(enabled);
            log::info!("[Sidecar] 載入代理開關: enabled={enabled}");
        }

        let stats = StatsManager::new();

        let state = Self {
            db,
            redb,
            cache,
            storage,
            crawler_manager,
            scheduler,
            config: Arc::new(RwLock::new(app_config)),
            config_path,
            rebuild: Arc::new(RebuildState::default()),
            stats,
        };

        // 啟動統計惰性刷盤背景協程（120 秒週期 + 500 筆閾值 + 停機保底）
        crate::stats::spawn_stats_flusher(state.db.clone(), state.stats.clone());

        // 配置檔熱重載：每 5 秒檢查 mtime
        crate::config::spawn_watcher(state.clone());

        Ok(state)
    }
}

/// 初始化日誌（`RUST_LOG=off|error|warn|info|debug|trace`，預設 `info`）。
///
/// 實作位於 `crate::logging`：同時輸出 stderr 與 `data/logs/server-YYYY-MM-DD.log`，
/// 跨日自動輪替，舊檔以 zstd 壓縮並保留最近 30 天。
pub fn init_logging() {
    crate::logging::init_logging();
}

/// 健康檢查：`GET /health`（A-04 起由 frontend 統一入口與 backend 獨立入口共用）。
#[get("/health")]
pub async fn health(state: web::Data<AppState>) -> impl Responder {
    // 簡單檢查資料庫連線是否存活
    let _ = sqlx::query("SELECT 1").execute(&state.db).await;
    "OK"
}

/// 託管嵌入式讀者前台靜態檔（Phase D）。
pub use crate::reader_assets::serve_reader;

/// 託管嵌入式管理後台靜態檔（PK-03，A-04 起由統一入口共用）。
///
/// `GET /admin` → 服務 `index.html`
/// `GET /admin/{path:.*}` → 服務其他靜態檔，找不到時 fallback 到 `index.html`（SPA 路由）
pub async fn serve_admin(req: HttpRequest) -> HttpResponse {
    // `/admin` 無路徑參數時 Path<String> 會擷取失敗（actix 亦不支援 Path<Option<T>>），
    // 故以 HttpRequest 路徑手動剝離 `/admin` 前綴，承接 `/admin` 與 `/admin/{path:.*}` 兩種路由
    let requested_path = req
        .path()
        .strip_prefix("/admin")
        .unwrap_or("")
        .trim_start_matches('/')
        .to_string();
    let file_path = if requested_path.is_empty() {
        "index.html".to_string()
    } else {
        requested_path
    };

    // 先嘗試直接匹配請求的檔案
    if let Some(file) = AdminAssets::get(&file_path) {
        let mime = mime_guess::from_path(&file_path).first_or_octet_stream();
        let content_type = if mime == mime_guess::mime::TEXT_HTML {
            "text/html; charset=utf-8".to_string()
        } else {
            mime.as_ref().to_string()
        };
        return HttpResponse::Ok()
            .content_type(content_type)
            .body(file.data.to_vec());
    }

    // 資源檔（.js/.css/圖片/字型等）缺失時回 404，勿以 HTML fallback，
    // 避免瀏覽器把 HTML 當 JS 解析而白屏（舊快取雜湊失效時亦便於排查）
    const ASSET_EXTENSIONS: &[&str] = &[
        "js", "mjs", "css", "svg", "png", "jpg", "jpeg", "gif", "ico", "webp", "woff", "woff2",
        "ttf", "eot", "map", "wasm", "json", "txt",
    ];
    let is_asset = std::path::Path::new(&file_path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| ASSET_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false);
    if is_asset {
        return HttpResponse::NotFound().body("Admin asset not found");
    }

    // 非資源路徑 fallback 到 index.html（SPA 路由）
    if let Some(file) = AdminAssets::get("index.html") {
        return HttpResponse::Ok()
            .content_type("text/html; charset=utf-8")
            .body(file.data.to_vec());
    }

    HttpResponse::NotFound().body("Admin assets not found")
}
