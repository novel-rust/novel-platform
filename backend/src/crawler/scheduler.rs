//! 自動排程服務（C 方案）
//!
//! 語義：
//! - `crawl_interval`（2H / 1D）是「本書目前所有章節爬完後，下次回來檢查新章節」的間隔。
//! - 每個到期配置會啟動一個 **book session**：
//!   抓章節列表 → 找出新章 → 以 30–120 秒間隔連續爬取（可設上限）→
//!   全部完成後才寫入 `next_crawl_at = now + interval`。
//! - 可開關，狀態儲存在 `settings` 表，重啟後保留。
//! - 同一本書同時只允許一個 session（記憶體內 running set）。

use crate::crawler::batch::BatchCrawler;
use crate::db::repository::{
    has_pending_crawl_tasks_for_book, list_due_crawl_books, update_crawl_book_next_crawl_at,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqlitePool;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::time::interval;

/// settings 表中的 scheduler 開關 key
pub const SCHEDULER_ENABLED_KEY: &str = "crawler_scheduler_enabled";

/// 掃描間隔（秒）
pub const SCAN_INTERVAL_SECS: u64 = 60;

/// 每個 session 最多爬取章節數；0 = 不限（預設爬完所有新章）
const DEFAULT_MAX_CHAPTERS_PER_SESSION: u32 = 0;

/// Scheduler 運行狀態快照
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulerStatus {
    pub enabled: bool,
    pub scan_interval_secs: u64,
    pub last_scan_at: Option<String>,
    pub due_count: u32,
    pub running_sessions: u32,
    pub max_chapters_per_session: u32,
}

/// 解析 crawl_interval 字串為秒數
///
/// 支援格式：'2H'（2 小時）、'1D'（1 天）、'6H'、'12H'、'2D' 等
pub fn parse_interval_seconds(interval: &str) -> Option<i64> {
    let s = interval.trim();
    if s.len() < 2 {
        return None;
    }

    let (num_str, unit) = s.split_at(s.len() - 1);
    let num: i64 = num_str.trim().parse().ok()?;

    match unit {
        "H" | "h" => Some(num * 3600),
        "D" | "d" => Some(num * 86400),
        _ => None,
    }
}

/// 計算下次爬取時間（UTC ISO8601）
pub fn compute_next_crawl_at(interval: &str) -> Option<String> {
    let secs = parse_interval_seconds(interval)?;
    let next = Utc::now() + chrono::Duration::seconds(secs);
    Some(next.to_rfc3339())
}

/// 回傳 0 代表不限章數（一次 session 爬完所有新章）
fn max_chapters_per_session() -> u32 {
    std::env::var("CRAWLER_MAX_CHAPTERS_PER_SESSION")
        .ok()
        .and_then(|value| value.trim().parse::<u32>().ok())
        .unwrap_or(DEFAULT_MAX_CHAPTERS_PER_SESSION)
}

#[derive(Clone)]
pub struct Scheduler {
    batch: Arc<BatchCrawler>,
    db: SqlitePool,
    enabled: Arc<AtomicBool>,
    running: Arc<Mutex<HashSet<i32>>>,
    last_scan_at: Arc<Mutex<Option<String>>>,
    due_count: Arc<AtomicU32>,
    session_limit: Arc<Semaphore>,
}

impl Scheduler {
    pub fn new(batch: Arc<BatchCrawler>, db: SqlitePool) -> Self {
        let max_sessions = std::env::var("CRAWLER_MAX_BOOK_SESSIONS")
            .ok()
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|value| *value >= 1)
            .unwrap_or(2);

        Self {
            batch,
            db,
            enabled: Arc::new(AtomicBool::new(true)),
            running: Arc::new(Mutex::new(HashSet::new())),
            last_scan_at: Arc::new(Mutex::new(None)),
            due_count: Arc::new(AtomicU32::new(0)),
            session_limit: Arc::new(Semaphore::new(max_sessions)),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
    }

    pub fn status(&self) -> SchedulerStatus {
        let running_sessions = self
            .running
            .lock()
            .map(|guard| guard.len() as u32)
            .unwrap_or(0);
        let last_scan_at = self
            .last_scan_at
            .lock()
            .ok()
            .and_then(|guard| guard.clone());

        SchedulerStatus {
            enabled: self.is_enabled(),
            scan_interval_secs: SCAN_INTERVAL_SECS,
            last_scan_at,
            due_count: self.due_count.load(Ordering::Relaxed),
            running_sessions,
            max_chapters_per_session: max_chapters_per_session(),
        }
    }

    /// 啟動背景掃描循環（每 SCAN_INTERVAL_SECS 秒掃描一次）
    pub async fn spawn_scan_loop(self: Arc<Self>) {
        let mut timer = interval(Duration::from_secs(SCAN_INTERVAL_SECS));

        loop {
            timer.tick().await;
            if !self.is_enabled() {
                continue;
            }

            match self.scan_and_submit().await {
                Ok(started) => {
                    if let Ok(mut last) = self.last_scan_at.lock() {
                        *last = Some(Utc::now().to_rfc3339());
                    }
                    log::info!("[Scheduler] 掃描完成，啟動 {started} 個 book session");
                }
                Err(err) => log::warn!("[Scheduler] 掃描失敗: {err}"),
            }
        }
    }

    /// 掃描到期配置，為每本書啟動一個 book session
    async fn scan_and_submit(
        &self,
    ) -> Result<u32, Box<dyn std::error::Error + Send + Sync>> {
        let due_books = list_due_crawl_books(&self.db).await?;
        self.due_count
            .store(due_books.len() as u32, Ordering::Relaxed);

        let mut started = 0u32;

        for book in due_books {
            let Some(interval) = book.crawl_interval.clone() else {
                continue;
            };

            // 上一輪任務尚未結束時不要重複提交，避免佇列堆疊
            if has_pending_crawl_tasks_for_book(&self.db, book.id)
                .await
                .unwrap_or(false)
            {
                log::debug!(
                    "[Scheduler] crawl_book_id={} 仍有排隊／執行中任務，跳過",
                    book.id
                );
                continue;
            }

            // 同一本書同時只允許一個 session
            {
                let mut running = match self.running.lock() {
                    Ok(guard) => guard,
                    Err(_) => continue,
                };
                if !running.insert(book.id) {
                    log::debug!(
                        "[Scheduler] crawl_book_id={} 已有 session 執行中，跳過",
                        book.id
                    );
                    continue;
                }
            }

            let batch = self.batch.clone();
            let db = self.db.clone();
            let running = self.running.clone();
            let limit = self.session_limit.clone();
            let book_id = book.id;

            tokio::spawn(async move {
                let _permit = limit.acquire_owned().await;

                // 走現有兩階段流程：list 任務會自動建立缺少的 chapters 記錄
                let result = batch.submit_book_session(book_id).await;

                // 成功：使用使用者設定的間隔；失敗：30 分鐘後重試，避免一次失敗就等 1D
                let next_crawl_at = match &result {
                    Ok(_) => compute_next_crawl_at(&interval),
                    Err(_) => {
                        let retry_minutes = std::env::var(
                            "CRAWLER_SESSION_FAILURE_RETRY_MIN",
                        )
                        .ok()
                        .and_then(|value| value.trim().parse::<i64>().ok())
                        .filter(|value| *value >= 1)
                        .unwrap_or(30);
                        Some(
                            (Utc::now() + chrono::Duration::minutes(retry_minutes))
                                .to_rfc3339(),
                        )
                    }
                };
                if let Err(err) =
                    update_crawl_book_next_crawl_at(&db, book_id, next_crawl_at).await
                {
                    log::warn!(
                        "[Scheduler] 更新 next_crawl_at 失敗 (crawl_book_id={book_id}): {err}"
                    );
                }

                if let Ok(mut running) = running.lock() {
                    running.remove(&book_id);
                }

                match result {
                    Ok(task_id) => log::info!(
                        "[Scheduler] session 已提交 crawl_book_id={book_id} list_task_id={task_id}"
                    ),
                    Err(err) => log::warn!(
                        "[Scheduler] session 提交失敗 crawl_book_id={book_id}: {err}"
                    ),
                }
            });

            started += 1;
        }

        Ok(started)
    }

    /// 手動觸發一次掃描（供 API 呼叫）
    pub async fn trigger_scan(
        &self,
    ) -> Result<u32, Box<dyn std::error::Error + Send + Sync>> {
        if !self.is_enabled() {
            return Ok(0);
        }

        let started = self.scan_and_submit().await?;
        if let Ok(mut last) = self.last_scan_at.lock() {
            *last = Some(Utc::now().to_rfc3339());
        }
        Ok(started)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_interval_hours() {
        assert_eq!(parse_interval_seconds("2H"), Some(7200));
        assert_eq!(parse_interval_seconds("6H"), Some(21600));
        assert_eq!(parse_interval_seconds("12H"), Some(43200));
        assert_eq!(parse_interval_seconds("1h"), Some(3600));
    }

    #[test]
    fn parse_interval_days() {
        assert_eq!(parse_interval_seconds("1D"), Some(86400));
        assert_eq!(parse_interval_seconds("2D"), Some(172800));
        assert_eq!(parse_interval_seconds("1d"), Some(86400));
    }

    #[test]
    fn parse_interval_invalid() {
        assert_eq!(parse_interval_seconds(""), None);
        assert_eq!(parse_interval_seconds("2"), None);
        assert_eq!(parse_interval_seconds("2X"), None);
        assert_eq!(parse_interval_seconds("abc"), None);
    }

    #[test]
    fn compute_next_crawl_at_works() {
        let next = compute_next_crawl_at("2H").unwrap();
        let now = Utc::now();
        let parsed = chrono::DateTime::parse_from_rfc3339(&next).unwrap();
        let parsed_utc = parsed.with_timezone(&Utc);
        let diff = (parsed_utc - now).num_seconds();
        assert!(diff > 3500 && diff < 7300, "diff={diff}");
    }
}
