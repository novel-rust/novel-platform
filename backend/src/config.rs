//! 應用配置檔（可熱重載）
//!
//! 預設路徑 `data/config.toml`，可用環境變數 `NOVEL_CONFIG` 覆寫。
//! 目前承載「章節內容快取」的雙重上限：
//! - `max_entries`：最多保留章節數
//! - `max_bytes`：總容量上限（位元組，key + value 的 UTF-8 長度）
//!
//! 檔案不存在時會自動寫入預設內容；執行期每 5 秒檢查 mtime，變更即熱重載。

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 預設配置檔路徑（相對執行目錄）
pub const DEFAULT_CONFIG_PATH: &str = "data/config.toml";

/// 預設監聽位址：0.0.0.0 表示所有網卡（對外服務）。
pub const DEFAULT_SERVER_HOST: &str = "0.0.0.0";

/// 預設監聽埠。
pub const DEFAULT_SERVER_PORT: u16 = 8080;

/// 解析伺服器監聽位址。
///
/// 來源依序為：已載入的 `.env` / 程序環境變數 → 預設值。
/// - `NOVEL_HOST`：綁定位址（`0.0.0.0` 對外、`127.0.0.1` 僅本機）
/// - `NOVEL_PORT`：1–65535
pub fn parse_server_bind(host: Option<&str>, port: Option<&str>) -> Result<(String, u16), String> {
    let host = host
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(DEFAULT_SERVER_HOST)
        .to_string();

    let port_raw = port
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("8080");
    let port = port_raw
        .parse::<u16>()
        .map_err(|_| format!("invalid NOVEL_PORT '{port_raw}' (expected 1-65535)"))?;
    if port == 0 {
        return Err("invalid NOVEL_PORT '0' (expected 1-65535)".to_string());
    }

    Ok((host, port))
}

/// 由環境變數取得監聽位址（`.env` 必須先載入）。
pub fn server_bind() -> Result<(String, u16), String> {
    let host = std::env::var("NOVEL_HOST").ok();
    let port = std::env::var("NOVEL_PORT").ok();
    parse_server_bind(host.as_deref(), port.as_deref())
}

/// 檔案監看間隔
pub const WATCH_INTERVAL: Duration = Duration::from_secs(5);

/// 整份應用配置
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct AppConfig {
    #[serde(default)]
    pub cache: CacheSection,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct CacheSection {
    #[serde(default)]
    pub chapter: ChapterCacheConfig,
}

/// 章節內容快取上限
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ChapterCacheConfig {
    /// 最多保留章節數量
    #[serde(default = "default_chapter_max_entries")]
    pub max_entries: u64,
    /// 總容量上限（位元組）
    #[serde(default = "default_chapter_max_bytes")]
    pub max_bytes: u64,
}

impl Default for ChapterCacheConfig {
    fn default() -> Self {
        Self {
            max_entries: default_chapter_max_entries(),
            max_bytes: default_chapter_max_bytes(),
        }
    }
}

fn default_chapter_max_entries() -> u64 {
    10_000
}

/// 128 MiB
fn default_chapter_max_bytes() -> u64 {
    128 * 1024 * 1024
}

impl ChapterCacheConfig {
    /// 防呆：至少 1 條、至少 1 MiB，避免設定成 0 造成快取完全失效。
    pub fn normalized(&self) -> Self {
        Self {
            max_entries: self.max_entries.max(1),
            max_bytes: self.max_bytes.max(1024 * 1024),
        }
    }
}

/// 取得配置檔路徑（環境變數優先）
pub fn config_path() -> PathBuf {
    std::env::var("NOVEL_CONFIG")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(DEFAULT_CONFIG_PATH))
}

/// 由資料庫路徑推導配置檔位置：與 `novel.db` 同目錄的 `config.toml`。
///
/// - 正式環境 `data/novel.db` → `data/config.toml`
/// - 測試/自訂路徑 → 落在同一暫存目錄，不污染專案
/// - `NOVEL_CONFIG` 仍可強制覆寫
pub fn config_path_for(db_path: &Path) -> PathBuf {
    if let Ok(p) = std::env::var("NOVEL_CONFIG") {
        return PathBuf::from(p);
    }
    db_path.with_file_name("config.toml")
}

/// 讀取配置檔
pub fn load(path: &Path) -> Result<AppConfig, Box<dyn std::error::Error + Send + Sync>> {
    let text = std::fs::read_to_string(path)?;
    let cfg: AppConfig = toml::from_str(&text)?;
    Ok(cfg)
}

/// 預設配置檔內容（含註解）
pub fn default_toml() -> String {
    let chapter = ChapterCacheConfig::default();
    format!(
        r#"# novel-platform 執行期配置
# 修改後 5 秒內自動生效，無需重啟。

[cache.chapter]
# 最多保留章節數量（條目數上限）
max_entries = {max_entries}
# 總容量上限（位元組，key + value 的 UTF-8 長度總和）
# 134217728 = 128 MiB
max_bytes = {max_bytes}
"#,
        max_entries = chapter.max_entries,
        max_bytes = chapter.max_bytes
    )
}

/// 讀取配置檔；不存在時建立預設檔
pub fn load_or_create(path: &Path) -> Result<AppConfig, Box<dyn std::error::Error + Send + Sync>> {
    if !path.exists() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, default_toml())?;
        log::info!("config file created: {}", path.display());
    }

    match load(path) {
        Ok(cfg) => {
            let normalized = AppConfig {
                cache: CacheSection {
                    chapter: cfg.cache.chapter.clone().normalized(),
                },
            };
            Ok(normalized)
        }
        Err(e) => {
            log::error!(
                "failed to parse config {}: {e}; falling back to defaults",
                path.display()
            );
            Ok(AppConfig::default())
        }
    }
}

/// 檔案最後修改時間（用於熱重載偵測）
pub fn mtime(path: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// 啟動配置檔監看任務：偵測 mtime 變更後熱重載章節快取上限
pub fn spawn_watcher(state: crate::AppState) {
    tokio::spawn(async move {
        let mut last = mtime(&state.config_path);
        loop {
            tokio::time::sleep(WATCH_INTERVAL).await;
            let current = mtime(&state.config_path);
            if current == last {
                continue;
            }
            last = current;

            match load(&state.config_path) {
                Ok(cfg) => {
                    let chapter = cfg.cache.chapter.clone().normalized();
                    state
                        .cache
                        .apply_chapter_limits(chapter.max_entries, chapter.max_bytes);
                    if let Ok(mut guard) = state.config.write() {
                        *guard = cfg;
                    }
                    log::info!(
                        "config reloaded from {}: chapter cache max_entries={}, max_bytes={}",
                        state.config_path.display(),
                        chapter.max_entries,
                        chapter.max_bytes
                    );
                }
                Err(e) => log::error!(
                    "config reload failed ({}): {e}; keeping previous settings",
                    state.config_path.display()
                ),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{parse_server_bind, DEFAULT_SERVER_HOST, DEFAULT_SERVER_PORT};

    #[test]
    fn server_bind_defaults() {
        let (host, port) = parse_server_bind(None, None).expect("defaults");
        assert_eq!(host, DEFAULT_SERVER_HOST);
        assert_eq!(port, DEFAULT_SERVER_PORT);
    }

    #[test]
    fn server_bind_trims_and_parses_overrides() {
        let (host, port) = parse_server_bind(Some(" 0.0.0.0 "), Some(" 9000 "))
            .expect("valid overrides");
        assert_eq!(host, "0.0.0.0");
        assert_eq!(port, 9000);
    }

    #[test]
    fn server_bind_treats_blank_as_default() {
        let (host, port) = parse_server_bind(Some(""), Some("")).expect("blank defaults");
        assert_eq!(host, DEFAULT_SERVER_HOST);
        assert_eq!(port, DEFAULT_SERVER_PORT);
    }

    #[test]
    fn server_bind_rejects_invalid_port() {
        assert!(parse_server_bind(None, Some("not-a-port")).is_err());
        assert!(parse_server_bind(None, Some("65536")).is_err());
        assert!(parse_server_bind(None, Some("0")).is_err());
    }
}
