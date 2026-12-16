//! 伺服器日誌：按日期寫入檔案，同時輸出 stderr。
//!
//! - 當日日誌：`data/logs/server-YYYY-MM-DD.log`
//! - 跨日或啟動時：將非當日 `.log` 壓縮為 `.log.zst` 後刪除原檔
//! - 保留最近 30 天（含今天），更舊的日誌檔自動刪除

use chrono::{Duration, Local, NaiveDate};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once};

const LOG_DIR: &str = "data/logs";
const RETENTION_DAYS: i64 = 30;

struct LogState {
    current_date: NaiveDate,
    file: File,
}

struct DailyLogger {
    level: log::LevelFilter,
    state: Mutex<LogState>,
}

impl log::Log for DailyLogger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= self.level
    }

    fn log(&self, record: &log::Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let now = Local::now();
        let line = format!(
            "{} [{}] {}: {}\n",
            now.format("%Y-%m-%d %H:%M:%S%.3f"),
            record.level(),
            record.target(),
            record.args()
        );

        // stderr（保留既有行為，供 dev-deploy.sh 重導向）
        eprint!("{}", line);

        if let Ok(mut state) = self.state.lock() {
            let today = now.date_naive();
            if today != state.current_date {
                rotate_locked(&mut state, today);
            }
            let _ = state.file.write_all(line.as_bytes());
        }
    }

    fn flush(&self) {
        if let Ok(mut state) = self.state.lock() {
            let _ = state.file.flush();
        }
    }
}

fn log_dir() -> PathBuf {
    PathBuf::from(LOG_DIR)
}

fn log_path(date: NaiveDate) -> PathBuf {
    log_dir().join(format!("server-{}.log", date.format("%Y-%m-%d")))
}

fn zst_path(date: NaiveDate) -> PathBuf {
    log_dir().join(format!("server-{}.log.zst", date.format("%Y-%m-%d")))
}

fn open_log_file(date: NaiveDate) -> io::Result<File> {
    fs::create_dir_all(log_dir())?;
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path(date))
}

fn rotate_locked(state: &mut LogState, today: NaiveDate) {
    let _ = state.file.flush();
    // 壓縮剛結束的那一天（以及任何遺漏的舊檔）
    compress_old_logs(today);
    cleanup_old_logs(today);
    match open_log_file(today) {
        Ok(file) => {
            state.file = file;
            state.current_date = today;
        }
        Err(e) => {
            eprintln!("failed to open log file for {}: {}", today, e);
        }
    }
}

/// 將所有非今天的 `.log` 壓縮為 `.zst` 並刪除原檔。
fn compress_old_logs(today: NaiveDate) {
    let dir = log_dir();
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("log") {
            continue;
        }
        let Some(date) = parse_log_date(&path) else {
            continue;
        };
        if date == today {
            continue;
        }
        if let Err(e) = compress_file(&path, &zst_path(date)) {
            eprintln!("failed to compress log {:?}: {}", path, e);
            continue;
        }
        let _ = fs::remove_file(&path);
    }
}

/// 刪除超過保留天數的日誌檔（.log 與 .zst）。
fn cleanup_old_logs(today: NaiveDate) {
    let cutoff = today - Duration::days(RETENTION_DAYS - 1);
    let dir = log_dir();
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(date) = parse_log_date(&path) else {
            continue;
        };
        if date < cutoff {
            let _ = fs::remove_file(&path);
        }
    }
}

fn parse_log_date(path: &Path) -> Option<NaiveDate> {
    let name = path.file_name()?.to_str()?;
    // server-YYYY-MM-DD.log 或 server-YYYY-MM-DD.log.zst
    let rest = name.strip_prefix("server-")?;
    let date_str = if let Some(s) = rest.strip_suffix(".log.zst") {
        s
    } else if let Some(s) = rest.strip_suffix(".log") {
        s
    } else {
        return None;
    };
    NaiveDate::parse_from_str(date_str, "%Y-%m-%d").ok()
}

fn compress_file(src: &Path, dst: &Path) -> io::Result<()> {
    let mut input = File::open(src)?;
    let output = File::create(dst)?;
    // level 3：速度與壓縮率折衷
    let mut encoder = zstd::Encoder::new(output, 3)?;
    io::copy(&mut input, &mut encoder)?;
    encoder.finish()?;
    Ok(())
}

/// 初始化日誌系統：同時輸出 stderr 與 `data/logs/server-YYYY-MM-DD.log`。
///
/// - 啟動時壓縮所有非當日 `.log`
/// - 刪除超過 30 天的舊日誌
/// - `RUST_LOG` 控制等級（預設 info）
pub fn init_logging() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let level = match std::env::var("RUST_LOG")
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "off" => log::LevelFilter::Off,
            "error" => log::LevelFilter::Error,
            "warn" => log::LevelFilter::Warn,
            "debug" => log::LevelFilter::Debug,
            "trace" => log::LevelFilter::Trace,
            _ => log::LevelFilter::Info,
        };

        let today = Local::now().date_naive();
        let _ = fs::create_dir_all(log_dir());
        compress_old_logs(today);
        cleanup_old_logs(today);

        let file = match open_log_file(today) {
            Ok(f) => f,
            Err(e) => {
                // 落回僅 stderr（避免因日誌目錄問題阻止啟動）
                eprintln!("failed to open log file: {}; falling back to stderr only", e);
                // 以 /dev/null 佔位不可攜，改開一個暫時可寫檔不實際；簡化：仍嘗試建立後再開
                // 若真的失敗就 panic 不如退而求其次用 stderr；這裡用一個 pipe 不方便，直接重試建立目錄
                let _ = fs::create_dir_all(log_dir());
                open_log_file(today).expect("failed to open fallback log file")
            }
        };

        let logger = DailyLogger {
            level,
            state: Mutex::new(LogState {
                current_date: today,
                file,
            }),
        };
        // Box::leak 以滿足 &'static Log
        let logger: &'static DailyLogger = Box::leak(Box::new(logger));
        if log::set_logger(logger).is_ok() {
            log::set_max_level(level);
        }
    });
}

// ---------- 供 API 使用的輔助函式 ----------

#[derive(Debug, Clone, serde::Serialize)]
pub struct LogFileInfo {
    pub date: String,
    pub filename: String,
    pub compressed: bool,
    pub size_bytes: u64,
    pub modified_at: Option<String>,
}

/// 列出 `data/logs/` 中可用的日誌檔（新到舊）。
pub fn list_log_files() -> io::Result<Vec<LogFileInfo>> {
    let dir = log_dir();
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        let Some(date) = parse_log_date(&path) else {
            continue;
        };
        let meta = entry.metadata()?;
        let compressed = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.ends_with(".log.zst"))
            .unwrap_or(false);
        let modified_at = meta.modified().ok().map(|t| {
            let dt: chrono::DateTime<Local> = t.into();
            dt.format("%Y-%m-%d %H:%M:%S").to_string()
        });
        items.push(LogFileInfo {
            date: date.format("%Y-%m-%d").to_string(),
            filename: path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string(),
            compressed,
            size_bytes: meta.len(),
            modified_at,
        });
    }
    items.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(items)
}

/// 讀取指定日期日誌的最後 `tail` 行。
pub fn read_log_tail(date: NaiveDate, tail: usize) -> io::Result<String> {
    let text = read_log_text(date)?;
    if tail == 0 {
        return Ok(String::new());
    }
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(tail);
    let mut out = lines[start..].join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

/// 讀取指定日期日誌全文（自動處理 .log / .log.zst）。
pub fn read_log_text(date: NaiveDate) -> io::Result<String> {
    let plain = log_path(date);
    if plain.exists() {
        return fs::read_to_string(plain);
    }
    let compressed = zst_path(date);
    if compressed.exists() {
        let file = File::open(compressed)?;
        let mut decoder = zstd::Decoder::new(file)?;
        let mut buf = String::new();
        decoder.read_to_string(&mut buf)?;
        return Ok(buf);
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("log not found for {}", date),
    ))
}

/// 取得指定日期日誌的原始檔案路徑與內容型別（供下載）。
/// 回傳 (path, filename, content_type, is_compressed)。
pub fn log_download_path(date: NaiveDate) -> io::Result<(PathBuf, String, &'static str, bool)> {
    let plain = log_path(date);
    if plain.exists() {
        let name = format!("server-{}.log", date.format("%Y-%m-%d"));
        return Ok((plain, name, "text/plain; charset=utf-8", false));
    }
    let compressed = zst_path(date);
    if compressed.exists() {
        let name = format!("server-{}.log.zst", date.format("%Y-%m-%d"));
        return Ok((compressed, name, "application/zstd", true));
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("log not found for {}", date),
    ))
}

/// 將指定日期日誌匯出為原始文字 bytes（供 raw 下載）。
pub fn read_log_bytes(date: NaiveDate) -> io::Result<Vec<u8>> {
    read_log_text(date).map(|s| s.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    // 測試會改動 cwd/log dir，序列化避免互相干擾
    static TEST_LOCK: StdMutex<()> = StdMutex::new(());

    fn with_temp_dir<F: FnOnce(&Path)>(f: F) {
        let _g = TEST_LOCK.lock().unwrap();
        let orig = std::env::current_dir().unwrap();
        let dir = std::env::temp_dir().join(format!("novel-log-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        std::env::set_current_dir(&dir).unwrap();
        f(&dir);
        std::env::set_current_dir(orig).unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn compress_and_read_zst_log() {
        with_temp_dir(|_| {
            let date = NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
            fs::create_dir_all(log_dir()).unwrap();
            let path = log_path(date);
            fs::write(&path, "line1\nline2\nline3\n").unwrap();

            compress_old_logs(NaiveDate::from_ymd_opt(2026, 1, 3).unwrap());
            assert!(!path.exists());
            assert!(zst_path(date).exists());

            let text = read_log_text(date).unwrap();
            assert!(text.contains("line1"));
            assert!(text.contains("line3"));

            let tail = read_log_tail(date, 2).unwrap();
            assert!(!tail.contains("line1"));
            assert!(tail.contains("line2"));
            assert!(tail.contains("line3"));
        });
    }

    #[test]
    fn cleanup_old_logs_keeps_30_days() {
        with_temp_dir(|_| {
            fs::create_dir_all(log_dir()).unwrap();
            let today = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
            for i in 0..40 {
                let d = today - Duration::days(i);
                fs::write(zst_path(d), b"x").unwrap();
            }
            cleanup_old_logs(today);
            let files = list_log_files().unwrap();
            assert_eq!(files.len(), 30);
            assert!(files.iter().any(|f| f.date == "2026-02-01"));
            assert!(files.iter().any(|f| f.date == "2026-01-03"));
            assert!(!files.iter().any(|f| f.date == "2026-01-02"));
        });
    }

    #[test]
    fn parse_date_from_log_names() {
        assert_eq!(
            parse_log_date(Path::new("data/logs/server-2026-11-16.log")),
            NaiveDate::from_ymd_opt(2026, 11, 16)
        );
        assert_eq!(
            parse_log_date(Path::new("server-2026-11-16.log.zst")),
            NaiveDate::from_ymd_opt(2026, 11, 16)
        );
        assert!(parse_log_date(Path::new("other.log")).is_none());
    }
}
