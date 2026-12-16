//! BookStatsEngine：多維度書籍統計與惰性聚合持久化引擎。
//!
//! 核心設計：
//! - 東八區時間桶（`time_buckets`）
//! - 記憶體增量聚合器 + 防刷去重（`buffer`）
//! - SQLite 寬表存取層（`repository`）
//! - 120 秒惰性刷盤 + 500 筆閾值觸發 + 優雅停機保底（本檔）

pub mod buffer;
pub mod reading_progress;
pub mod repository;
pub mod time_buckets;

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use actix_web::cookie::{time::Duration as CookieDuration, Cookie, SameSite};
use actix_web::HttpRequest;
use sqlx::sqlite::SqlitePool;
use tokio::sync::{watch, Notify};

pub use buffer::{StatDelta, StatsBuffer};
pub use reading_progress::ReadingProgressBuffer;
pub use repository::{MergedBookStats, StatMetric, StatPeriod};
pub use time_buckets::{current_buckets_cst, TimeBuckets};

use buffer::FLUSH_THRESHOLD;
use reading_progress::{ReadingProgress, PROGRESS_FLUSH_THRESHOLD};
use repository::{apply_deltas, merge_book_stats, read_book_stats};

use crate::handlers::auth_guard::{verify_bearer_token, READER_SESSION_COOKIE, ROLE_MEMBER};

/// 匿名訪客 cookie 名稱（防刷 client_id 來源之一）。
pub const VISITOR_COOKIE: &str = "visitor_id";
/// 背景刷盤定時器週期（秒）。
pub const FLUSH_INTERVAL_SECS: u64 = 120;
/// 防刷去重 TTL（秒）。
pub const DEDUP_TTL_SECS: u64 = 600;
/// 防刷去重快取容量。
pub const DEDUP_MAX_CAPACITY: u64 = 50_000;

/// 統計引擎管理器（掛載於 `AppState`）。
pub struct StatsManager {
    buffer: Arc<StatsBuffer>,
    /// 會員閱讀進度緩衝（與書籍統計共用刷盤協程）
    progress: Arc<ReadingProgressBuffer>,
    dedup: moka::future::Cache<String, ()>,
    flush_notify: Arc<Notify>,
    shutdown_tx: watch::Sender<bool>,
    flush_done: Arc<Notify>,
    /// 最近一次批量提交時間（Unix 秒），供後台顯示下次提交時間。
    last_flush_at: Arc<AtomicI64>,
}

impl Clone for StatsManager {
    fn clone(&self) -> Self {
        Self {
            buffer: self.buffer.clone(),
            progress: self.progress.clone(),
            dedup: self.dedup.clone(),
            flush_notify: self.flush_notify.clone(),
            shutdown_tx: self.shutdown_tx.clone(),
            flush_done: self.flush_done.clone(),
            last_flush_at: self.last_flush_at.clone(),
        }
    }
}

impl Default for StatsManager {
    fn default() -> Self {
        Self::new()
    }
}

impl StatsManager {
    pub fn new() -> Self {
        let (shutdown_tx, _) = watch::channel(false);
        Self {
            buffer: Arc::new(StatsBuffer::new()),
            progress: Arc::new(ReadingProgressBuffer::new()),
            dedup: moka::future::Cache::builder()
                .max_capacity(DEDUP_MAX_CAPACITY)
                .time_to_live(Duration::from_secs(DEDUP_TTL_SECS))
                .build(),
            flush_notify: Arc::new(Notify::new()),
            shutdown_tx,
            flush_done: Arc::new(Notify::new()),
            last_flush_at: Arc::new(AtomicI64::new(chrono::Utc::now().timestamp())),
        }
    }

    /// 記錄一次點擊（client_id × book_id 去重，10 分鐘內重複忽略）。
    ///
    /// 回傳 `true` 表示本次為實際計數（未被去重），供呼叫端同步更新 `books.view_count`。
    pub async fn record_view(&self, book_id: i32, client_id: &str) -> bool {
        let key = format!("v:{client_id}:{book_id}");
        if self.dedup.get(&key).await.is_some() {
            return false;
        }
        self.dedup.insert(key, ()).await;
        self.apply(book_id, StatDelta { views: 1, ..Default::default() });
        true
    }

    /// 記錄收藏變動（+1 收藏、-1 取消收藏）。
    pub fn record_fav(&self, book_id: i32, delta: i64) {
        self.apply(book_id, StatDelta { favs: delta, ..Default::default() });
    }

    /// 記錄一次推薦（client_id × book_id 防刷去重，10 分鐘內重複忽略）。
    pub async fn record_vote(&self, book_id: i32, client_id: &str) {
        let key = format!("r:{client_id}:{book_id}");
        if self.dedup.get(&key).await.is_some() {
            return;
        }
        self.dedup.insert(key, ()).await;
        self.apply(book_id, StatDelta { votes: 1, ..Default::default() });
    }

    /// 記錄登入會員的閱讀進度（先入記憶體緩衝，背景批量落盤）。
    pub fn record_reading_progress(
        &self,
        user_id: i32,
        book_id: i32,
        chapter_num: i32,
        progress: i32,
    ) {
        let pending = self
            .progress
            .record(user_id, book_id, chapter_num, progress, chrono::Utc::now().timestamp());
        if pending >= PROGRESS_FLUSH_THRESHOLD {
            self.flush_notify.notify_one();
        }
    }

    fn apply(&self, book_id: i32, delta: StatDelta) {
        let pending = self.buffer.add(book_id, delta);
        if pending >= FLUSH_THRESHOLD {
            self.flush_notify.notify_one();
        }
    }

    /// 讀取單書合併統計（持久化基數經當前桶校正 + 記憶體增量）。
    pub async fn book_stats(
        &self,
        pool: &SqlitePool,
        book_id: i32,
    ) -> Result<MergedBookStats, sqlx::Error> {
        let db = read_book_stats(pool, book_id).await?;
        let delta = self.buffer.get(book_id);
        Ok(merge_book_stats(db.as_ref(), delta, &current_buckets_cst()))
    }

    /// 書籍統計映射表是否為空（定時器空轉判斷）。
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// 閱讀進度緩衝是否為空。
    pub fn progress_empty(&self) -> bool {
        self.progress.is_empty()
    }

    fn buffer(&self) -> &Arc<StatsBuffer> {
        &self.buffer
    }

    fn progress_buffer(&self) -> &Arc<ReadingProgressBuffer> {
        &self.progress
    }

    fn flush_notify(&self) -> &Arc<Notify> {
        &self.flush_notify
    }

    fn flush_done(&self) -> &Arc<Notify> {
        &self.flush_done
    }

    /// 立即將閱讀進度緩衝落盤（供停機或需要即時一致的場景）。
    pub async fn flush_reading_progress(
        &self,
        pool: &SqlitePool,
    ) -> Result<usize, sqlx::Error> {
        flush_reading_progress_to_sqlite(pool, &self.progress).await
    }

    /// 目前書籍統計待落盤增量快照。
    pub fn snapshot_stats(&self) -> std::collections::HashMap<String, StatDelta> {
        self.buffer.snapshot()
    }

    /// 目前閱讀進度待落盤快照。
    pub fn snapshot_progress(&self) -> std::collections::HashMap<(i32, i32), ReadingProgress> {
        self.progress.snapshot()
    }

    /// 累計未落盤的統計操作次數。
    pub fn pending_stats_ops(&self) -> usize {
        self.buffer.pending_ops()
    }

    /// 累計未落盤的閱讀進度操作次數。
    pub fn pending_progress_ops(&self) -> usize {
        self.progress.pending_ops()
    }

    /// 最近一次批量提交時間（Unix 秒）。
    pub fn last_flush_at(&self) -> i64 {
        self.last_flush_at.load(Ordering::Relaxed)
    }

    fn mark_flushed(&self) {
        self.last_flush_at
            .store(chrono::Utc::now().timestamp(), Ordering::Relaxed);
    }

    /// 立即批量提交統計與閱讀進度（供後台手動提交）。
    pub async fn flush_now(&self, pool: &SqlitePool) -> Result<(usize, usize), sqlx::Error> {
        let stats = flush_to_sqlite(pool, &self.buffer).await?;
        let progress = flush_reading_progress_to_sqlite(pool, &self.progress).await?;
        self.mark_flushed();
        Ok((stats, progress))
    }

    /// 優雅停機：通知背景協程停止，並強制將非空增量全數落盤。
    pub async fn shutdown(&self, pool: &SqlitePool) {
        let _ = self.shutdown_tx.send(true);
        if let Err(e) = flush_to_sqlite(pool, &self.buffer).await {
            log::error!("stats flush (shutdown) failed: {e}");
        }
        if let Err(e) = flush_reading_progress_to_sqlite(pool, &self.progress).await {
            log::error!("reading progress flush (shutdown) failed: {e}");
        }
        self.mark_flushed();
        // 最多等 3 秒讓背景協程退出；逾時不阻塞進程退出。
        let _ = tokio::time::timeout(Duration::from_secs(3), self.flush_done.notified()).await;
    }
}

/// 惰性刷盤：映射表為空時直接跳過（不開任何 SQLite 連線/交易）。
pub async fn flush_to_sqlite(
    pool: &SqlitePool,
    buffer: &StatsBuffer,
) -> Result<usize, sqlx::Error> {
    if buffer.is_empty() {
        return Ok(0);
    }

    let deltas = buffer.drain();
    let buckets = current_buckets_cst();
    let now_unix = chrono::Utc::now().timestamp();

    match apply_deltas(pool, &deltas, &buckets, now_unix).await {
        Ok(n) => Ok(n),
        Err(e) => {
            // 暫時性錯誤：把未寫入增量合併回緩衝，防止數據遺失。
            buffer.merge_back(deltas);
            Err(e)
        }
    }
}

/// 閱讀進度批量落盤：為空時直接跳過；失敗時合併回緩衝。
pub async fn flush_reading_progress_to_sqlite(
    pool: &SqlitePool,
    buffer: &ReadingProgressBuffer,
) -> Result<usize, sqlx::Error> {
    if buffer.is_empty() {
        return Ok(0);
    }
    let pending = buffer.drain();
    match apply_reading_progress(pool, &pending).await {
        Ok(n) => Ok(n),
        Err(e) => {
            buffer.merge_back(pending);
            Err(e)
        }
    }
}

async fn apply_reading_progress(
    pool: &SqlitePool,
    pending: &std::collections::HashMap<(i32, i32), ReadingProgress>,
) -> Result<usize, sqlx::Error> {
    if pending.is_empty() {
        return Ok(0);
    }
    let mut tx = pool.begin().await?;
    for ((user_id, book_id), p) in pending {
        sqlx::query(
            "INSERT INTO reading_history (user_id, book_id, chapter_num, progress, last_read_at) \
             VALUES (?1, ?2, ?3, ?4, datetime(?5, 'unixepoch')) \
             ON CONFLICT(user_id, book_id) DO UPDATE SET \
               chapter_num = excluded.chapter_num, \
               progress = excluded.progress, \
               last_read_at = excluded.last_read_at",
        )
        .bind(user_id)
        .bind(book_id)
        .bind(p.chapter_num)
        .bind(p.progress)
        .bind(p.updated_at)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(pending.len())
}

/// 啟動背景刷盤協程。
pub fn spawn_stats_flusher(pool: SqlitePool, manager: StatsManager) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(FLUSH_INTERVAL_SECS));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut shutdown_rx = manager.shutdown_tx.subscribe();

        loop {
            tokio::select! {
                _ = interval.tick() => {
                    // 關鍵約束：兩個緩衝都為空時完全跳過（空轉零 I/O）
                    let had_stats = !manager.is_empty();
                    let had_progress = !manager.progress_empty();
                    if had_stats {
                        if let Err(e) = flush_to_sqlite(&pool, manager.buffer()).await {
                            log::error!("stats flush (interval) failed: {e}");
                        }
                    }
                    if had_progress {
                        if let Err(e) =
                            flush_reading_progress_to_sqlite(&pool, manager.progress_buffer()).await
                        {
                            log::error!("reading progress flush (interval) failed: {e}");
                        }
                    }
                    if had_stats || had_progress {
                        manager.mark_flushed();
                    }
                }
                _ = manager.flush_notify().notified() => {
                    let had_stats = !manager.is_empty();
                    let had_progress = !manager.progress_empty();
                    if had_stats {
                        if let Err(e) = flush_to_sqlite(&pool, manager.buffer()).await {
                            log::error!("stats flush (threshold) failed: {e}");
                        }
                    }
                    if had_progress {
                        if let Err(e) =
                            flush_reading_progress_to_sqlite(&pool, manager.progress_buffer()).await
                        {
                            log::error!("reading progress flush (threshold) failed: {e}");
                        }
                    }
                    if had_stats || had_progress {
                        manager.mark_flushed();
                    }
                }
                res = shutdown_rx.changed() => {
                    let stop = res.is_err() || *shutdown_rx.borrow();
                    if stop {
                        let had_stats = !manager.is_empty();
                        let had_progress = !manager.progress_empty();
                        if had_stats {
                            if let Err(e) = flush_to_sqlite(&pool, manager.buffer()).await {
                                log::error!("stats flush (shutdown) failed: {e}");
                            }
                        }
                        if had_progress {
                            if let Err(e) =
                                flush_reading_progress_to_sqlite(&pool, manager.progress_buffer()).await
                            {
                                log::error!("reading progress flush (shutdown) failed: {e}");
                            }
                        }
                        if had_stats || had_progress {
                            manager.mark_flushed();
                        }
                        manager.flush_done().notify_waiters();
                        break;
                    }
                }
            }
        }
    });
}

/// 防刷 client_id 解析結果。
pub struct ClientIdentity {
    /// 去重鍵（`m:{user_id}` / `v:{uuid}` / `ip:{addr}`）。
    pub key: String,
    /// 若為首次拜訪（無 cookie 且未登入），回傳應寫入的新訪客 cookie 值。
    pub new_visitor_cookie: Option<String>,
}

/// 解析 client_id：登入會員用 user_id，否則用持久匿訪客 cookie，再退回 IP。
pub fn identify_client(req: &HttpRequest) -> ClientIdentity {
    if let Some(cookie) = req.cookie(READER_SESSION_COOKIE) {
        if let Ok(claims) = verify_bearer_token(cookie.value()) {
            if claims.role.as_deref() == Some(ROLE_MEMBER) {
                return ClientIdentity {
                    key: format!("m:{}", claims.sub),
                    new_visitor_cookie: None,
                };
            }
        }
    }

    if let Some(cookie) = req.cookie(VISITOR_COOKIE) {
        return ClientIdentity {
            key: format!("v:{}", cookie.value()),
            new_visitor_cookie: None,
        };
    }

    let ip = req
        .connection_info()
        .realip_remote_addr()
        .unwrap_or("unknown")
        .to_string();
    ClientIdentity {
        key: format!("ip:{ip}"),
        new_visitor_cookie: Some(uuid::Uuid::new_v4().to_string()),
    }
}

/// 建立持久匿訪客 cookie（365 天，httpOnly）。
pub fn visitor_cookie(req: &HttpRequest, value: String) -> Cookie<'static> {
    let secure = req.connection_info().scheme() == "https";
    Cookie::build(VISITOR_COOKIE, value)
        .path("/")
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(secure)
        .max_age(CookieDuration::days(365))
        .finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    /// 空緩衝零交易：不建立 `book_stats` 表，若 flush 未提前 return 會因缺表而 Err。
    #[tokio::test]
    async fn empty_buffer_flush_returns_ok_without_db_access() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("open in-memory sqlite");
        let buffer = StatsBuffer::new();
        let n = flush_to_sqlite(&pool, &buffer).await.expect("empty flush is ok");
        assert_eq!(n, 0);
    }

    /// 防刷去重：同一 client 重複點擊只計一次，不同 client 各計一次。
    #[tokio::test]
    async fn record_view_dedups_same_client() {
        let mgr = StatsManager::new();
        mgr.record_view(1, "c1").await;
        mgr.record_view(1, "c1").await; // 重複，忽略
        assert_eq!(mgr.buffer.get(1).views, 1);
        mgr.record_view(1, "c2").await;
        assert_eq!(mgr.buffer.get(1).views, 2);
    }
}
