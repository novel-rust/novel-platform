//! `book_stats` 寬表的 SQLite 存取層（sqlx）。
//!
//! 包含：單書統計讀取、批次 UPSERT（單一交易）、排行榜查詢，
//! 以及「持久化基數 + 記憶體增量」的即時合併邏輯。

use std::collections::HashMap;

use serde::Serialize;
use sqlx::sqlite::SqlitePool;

use super::buffer::StatDelta;
use super::time_buckets::TimeBuckets;

/// `book_stats` 建表語句（與 `0028_book_stats.up.sql` 一致，供測試建立記憶體表）。
pub const BOOK_STATS_DDL: &str = r#"
CREATE TABLE book_stats (
    book_id INTEGER PRIMARY KEY,
    day_key INTEGER NOT NULL DEFAULT 0,
    week_key TEXT NOT NULL DEFAULT '',
    month_key INTEGER NOT NULL DEFAULT 0,
    views_day INTEGER NOT NULL DEFAULT 0,
    views_week INTEGER NOT NULL DEFAULT 0,
    views_month INTEGER NOT NULL DEFAULT 0,
    views_total INTEGER NOT NULL DEFAULT 0,
    favs_day INTEGER NOT NULL DEFAULT 0,
    favs_week INTEGER NOT NULL DEFAULT 0,
    favs_month INTEGER NOT NULL DEFAULT 0,
    favs_total INTEGER NOT NULL DEFAULT 0,
    votes_day INTEGER NOT NULL DEFAULT 0,
    votes_week INTEGER NOT NULL DEFAULT 0,
    votes_month INTEGER NOT NULL DEFAULT 0,
    votes_total INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL DEFAULT 0
);
"#;

/// 測試用 `books` 最小 DDL（query_rankings 需 JOIN books）。
pub const TEST_BOOKS_DDL: &str = r#"
CREATE TABLE books (
    id INTEGER PRIMARY KEY,
    public_id INTEGER,
    title TEXT NOT NULL,
    author TEXT NOT NULL,
    cover TEXT,
    description TEXT,
    status TEXT NOT NULL DEFAULT 'ongoing',
    word_count INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    is_hidden INTEGER NOT NULL DEFAULT 0,
    is_adult INTEGER NOT NULL DEFAULT 0
);
"#;

/// 單書統計持久化基數（12 維 + 時間桶標記）。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct BookStatsRow {
    pub book_id: i32,
    pub day_key: i64,
    pub week_key: String,
    pub month_key: i64,
    pub views_day: i64,
    pub views_week: i64,
    pub views_month: i64,
    pub views_total: i64,
    pub favs_day: i64,
    pub favs_week: i64,
    pub favs_month: i64,
    pub favs_total: i64,
    pub votes_day: i64,
    pub votes_week: i64,
    pub votes_month: i64,
    pub votes_total: i64,
    pub updated_at: i64,
}

/// 單一指標的四個時間維度。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct PeriodCounts {
    pub day: i64,
    pub week: i64,
    pub month: i64,
    pub total: i64,
}

/// 合併後（持久化 + 記憶體增量）的完整 12 維統計。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct MergedBookStats {
    pub views: PeriodCounts,
    pub favs: PeriodCounts,
    pub votes: PeriodCounts,
}

/// 排行榜指標白名單。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatMetric {
    Views,
    Favs,
    Votes,
}

impl StatMetric {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "views" => Some(Self::Views),
            "favs" => Some(Self::Favs),
            "votes" => Some(Self::Votes),
            _ => None,
        }
    }

    fn column(self) -> &'static str {
        match self {
            Self::Views => "views",
            Self::Favs => "favs",
            Self::Votes => "votes",
        }
    }
}

/// 排行榜時間維度白名單。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatPeriod {
    Day,
    Week,
    Month,
    Total,
}

impl StatPeriod {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "day" => Some(Self::Day),
            "week" => Some(Self::Week),
            "month" => Some(Self::Month),
            "total" => Some(Self::Total),
            _ => None,
        }
    }

    fn suffix(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Total => "total",
        }
    }
}

/// 排行榜查詢結果（內部，供 handler 組 DTO）。
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RankingRow {
    pub id: i32,
    pub public_id: Option<i64>,
    pub title: String,
    pub author: String,
    pub cover: Option<String>,
    pub description: Option<String>,
    pub status: String,
    pub is_adult: bool,
    pub word_count: i64,
    pub updated_at: String,
    pub metric_value: i64,
}

/// 排行榜查詢過濾條件。
#[derive(Debug, Clone, Default)]
pub struct RankingFilter {
    /// 僅回傳指定狀態的書籍（如 `completed`）。
    pub status: Option<String>,
    /// 僅回傳最近 N 天內有更新的書籍。
    pub updated_within_days: Option<i64>,
}

/// 批次 UPSERT（跨期 CASE 重置 + favs 非負），與規格 SQL 一致。
/// `?2`=day_key、`?3`=week_key、`?4`=month_key、`?5`=views、`?6`=favs、`?7`=votes、`?8`=updated_at。
const UPSERT_SQL: &str = r#"
INSERT INTO book_stats (
    book_id, day_key, week_key, month_key,
    views_day, views_week, views_month, views_total,
    favs_day, favs_week, favs_month, favs_total,
    votes_day, votes_week, votes_month, votes_total,
    updated_at
) VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?5, ?5, MAX(0, ?6), MAX(0, ?6), MAX(0, ?6), MAX(0, ?6), ?7, ?7, ?7, ?7, ?8)
ON CONFLICT(book_id) DO UPDATE SET
    views_day   = CASE WHEN day_key = ?2 THEN views_day + ?5 ELSE ?5 END,
    views_week  = CASE WHEN week_key = ?3 THEN views_week + ?5 ELSE ?5 END,
    views_month = CASE WHEN month_key = ?4 THEN views_month + ?5 ELSE ?5 END,
    views_total = views_total + ?5,
    favs_day    = MAX(0, CASE WHEN day_key = ?2 THEN favs_day + ?6 ELSE ?6 END),
    favs_week   = MAX(0, CASE WHEN week_key = ?3 THEN favs_week + ?6 ELSE ?6 END),
    favs_month  = MAX(0, CASE WHEN month_key = ?4 THEN favs_month + ?6 ELSE ?6 END),
    favs_total  = MAX(0, favs_total + ?6),
    votes_day   = CASE WHEN day_key = ?2 THEN votes_day + ?7 ELSE ?7 END,
    votes_week  = CASE WHEN week_key = ?3 THEN votes_week + ?7 ELSE ?7 END,
    votes_month = CASE WHEN month_key = ?4 THEN votes_month + ?7 ELSE ?7 END,
    votes_total = votes_total + ?7,
    day_key     = ?2,
    week_key    = ?3,
    month_key   = ?4,
    updated_at  = ?8;
"#;

/// 讀取指定書籍的持久化基數；不存在時回傳 `None`。
pub async fn read_book_stats(
    pool: &SqlitePool,
    book_id: i32,
) -> Result<Option<BookStatsRow>, sqlx::Error> {
    sqlx::query_as::<_, BookStatsRow>(
        "SELECT book_id, day_key, week_key, month_key,
                views_day, views_week, views_month, views_total,
                favs_day, favs_week, favs_month, favs_total,
                votes_day, votes_week, votes_month, votes_total,
                updated_at
         FROM book_stats WHERE book_id = ?1",
    )
    .bind(book_id)
    .fetch_optional(pool)
    .await
}

/// 在單一 SQLite 交易內批次 UPSERT 全部增量，回傳實際處理筆數。
pub async fn apply_deltas(
    pool: &SqlitePool,
    deltas: &HashMap<String, StatDelta>,
    buckets: &TimeBuckets,
    now_unix: i64,
) -> Result<usize, sqlx::Error> {
    if deltas.is_empty() {
        return Ok(0);
    }

    let mut tx = pool.begin().await?;
    for (book_id_str, delta) in deltas {
        let book_id: i32 = match book_id_str.parse() {
            Ok(id) if id > 0 => id,
            _ => continue,
        };
        sqlx::query(UPSERT_SQL)
            .bind(book_id)
            .bind(buckets.day_key)
            .bind(&buckets.week_key)
            .bind(buckets.month_key)
            .bind(delta.views)
            .bind(delta.favs)
            .bind(delta.votes)
            .bind(now_unix)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    Ok(deltas.len())
}

/// 排行榜查詢：動態組合白名單欄位與當前東八區時間桶過濾條件。
pub async fn query_rankings(
    pool: &SqlitePool,
    metric: StatMetric,
    period: StatPeriod,
    limit: i32,
    filter: &RankingFilter,
) -> Result<Vec<RankingRow>, sqlx::Error> {
    let col = format!("{}_{}", metric.column(), period.suffix());

    // 白名單欄位由列舉構成，不含任何使用者輸入，無注入風險。
    let select = format!(
        "SELECT b.id, b.public_id, b.title, b.author, b.cover, b.description, b.status, b.is_adult, b.word_count, b.updated_at, s.{col} AS metric_value \
         FROM book_stats s JOIN books b ON b.id = s.book_id"
    );

    enum Param {
        Int(i64),
        Text(String),
    }

    let mut wheres: Vec<String> = Vec::new();
    let mut params: Vec<Param> = Vec::new();

    let buckets = super::time_buckets::current_buckets_cst();
    match period {
        StatPeriod::Day => {
            wheres.push("s.day_key = ?".to_string());
            params.push(Param::Int(buckets.day_key));
        }
        StatPeriod::Week => {
            wheres.push("s.week_key = ?".to_string());
            params.push(Param::Text(buckets.week_key.clone()));
        }
        StatPeriod::Month => {
            wheres.push("s.month_key = ?".to_string());
            params.push(Param::Int(buckets.month_key));
        }
        StatPeriod::Total => {}
    }

    wheres.push(format!("s.{col} > 0"));
    wheres.push("b.is_hidden = 0".to_string());

    // 狀態過濾（如已完結榜單）。
    if let Some(status) = &filter.status {
        wheres.push("b.status = ?".to_string());
        params.push(Param::Text(status.clone()));
    }
    // 「30 天內有更新」過濾（如新書榜單）。
    if let Some(days) = filter.updated_within_days {
        if days > 0 {
            wheres.push("b.updated_at >= datetime('now', ?)".to_string());
            params.push(Param::Text(format!("-{days} days")));
        }
    }

    let sql = format!(
        "{select} WHERE {} ORDER BY s.{col} DESC, s.book_id DESC LIMIT ?",
        wheres.join(" AND ")
    );

    let mut query = sqlx::query_as::<_, RankingRow>(&sql);
    for param in params {
        query = match param {
            Param::Int(v) => query.bind(v),
            Param::Text(s) => query.bind(s),
        };
    }
    let rows = query.bind(limit).fetch_all(pool).await?;

    Ok(rows)
}

/// 即時合併：持久化基數（經當前桶校正過期值）＋ 記憶體增量。
pub fn merge_book_stats(
    db: Option<&BookStatsRow>,
    delta: StatDelta,
    now: &TimeBuckets,
) -> MergedBookStats {
    let (views_day, views_week, views_month, views_total) = match db {
        Some(r) => (
            if r.day_key == now.day_key { r.views_day } else { 0 },
            if r.week_key == now.week_key { r.views_week } else { 0 },
            if r.month_key == now.month_key { r.views_month } else { 0 },
            r.views_total,
        ),
        None => (0, 0, 0, 0),
    };

    let (favs_day, favs_week, favs_month, favs_total) = match db {
        Some(r) => (
            if r.day_key == now.day_key { r.favs_day } else { 0 },
            if r.week_key == now.week_key { r.favs_week } else { 0 },
            if r.month_key == now.month_key { r.favs_month } else { 0 },
            r.favs_total,
        ),
        None => (0, 0, 0, 0),
    };

    let (votes_day, votes_week, votes_month, votes_total) = match db {
        Some(r) => (
            if r.day_key == now.day_key { r.votes_day } else { 0 },
            if r.week_key == now.week_key { r.votes_week } else { 0 },
            if r.month_key == now.month_key { r.votes_month } else { 0 },
            r.votes_total,
        ),
        None => (0, 0, 0, 0),
    };

    MergedBookStats {
        views: PeriodCounts {
            day: views_day + delta.views,
            week: views_week + delta.views,
            month: views_month + delta.views,
            total: views_total + delta.views,
        },
        // 收藏支援 -1，讀取端亦確保非負（與 UPSERT 的 MAX(0) 語意一致）
        favs: PeriodCounts {
            day: (favs_day + delta.favs).max(0),
            week: (favs_week + delta.favs).max(0),
            month: (favs_month + delta.favs).max(0),
            total: (favs_total + delta.favs).max(0),
        },
        votes: PeriodCounts {
            day: votes_day + delta.votes,
            week: votes_week + delta.votes,
            month: votes_month + delta.votes,
            total: votes_total + delta.votes,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use sqlx::sqlite::SqlitePoolOptions;

    use crate::stats::time_buckets::buckets_for_date;

    fn buckets(ymd: (i32, u32, u32)) -> TimeBuckets {
        buckets_for_date(NaiveDate::from_ymd_opt(ymd.0, ymd.1, ymd.2).unwrap())
    }

    async fn mem_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("open in-memory sqlite");
        sqlx::query(BOOK_STATS_DDL)
            .execute(&pool)
            .await
            .expect("create book_stats");
        pool
    }

    /// 建立含 `books` 與 `book_stats` 的記憶體表（供測試排行榜）。
    async fn mem_pool_full() -> SqlitePool {
        let pool = mem_pool().await;
        sqlx::query(TEST_BOOKS_DDL)
            .execute(&pool)
            .await
            .expect("create books");
        pool
    }

    #[test]
    fn merge_includes_delta_before_flush() {
        let now = buckets((2026, 11, 23));
        let db = None;
        let merged = merge_book_stats(db, StatDelta { views: 3, favs: 1, votes: 2 }, &now);
        assert_eq!(merged.views.day, 3);
        assert_eq!(merged.views.total, 3);
        assert_eq!(merged.favs.day, 1);
        assert_eq!(merged.votes.day, 2);
    }

    #[test]
    fn merge_resets_stale_day_but_keeps_week_month_total() {
        let now = buckets((2026, 11, 23)); // day 20261123
        let db = BookStatsRow {
            book_id: 1,
            day_key: 20261122, // 舊的一天
            week_key: "2026-W48".to_string(), // 同週
            month_key: 202611, // 同月
            views_day: 100,
            views_week: 200,
            views_month: 300,
            views_total: 400,
            favs_day: 1,
            favs_week: 2,
            favs_month: 3,
            favs_total: 4,
            votes_day: 5,
            votes_week: 6,
            votes_month: 7,
            votes_total: 8,
            updated_at: 0,
        };
        let merged = merge_book_stats(Some(&db), StatDelta { views: 1, ..Default::default() }, &now);
        // 日維度因跨日歸零重計，僅含增量
        assert_eq!(merged.views.day, 1);
        // 週/月/總計保留累加
        assert_eq!(merged.views.week, 201);
        assert_eq!(merged.views.month, 301);
        assert_eq!(merged.views.total, 401);
    }

    #[test]
    fn merge_clamps_favs_non_negative() {
        let now = buckets((2026, 11, 23));
        let merged = merge_book_stats(None, StatDelta { favs: -1, ..Default::default() }, &now);
        assert_eq!(merged.favs.total, 0);
    }

    #[tokio::test]
    async fn upsert_resets_stale_day_on_write() {
        let pool = mem_pool().await;
        let old = buckets((2026, 11, 23)); // 舊日 20261123，同週 W49、同月 202611
        let new = buckets((2026, 11, 24)); // 新日 20261124，跨日但同週同月

        // 舊日寫入 views=10
        let mut deltas = HashMap::new();
        deltas.insert("1".to_string(), StatDelta { views: 10, favs: 2, votes: 3 });
        apply_deltas(&pool, &deltas, &old, 0).await.unwrap();

        // 新日再寫 views=1（同週同月）
        let mut deltas2 = HashMap::new();
        deltas2.insert("1".to_string(), StatDelta { views: 1, ..Default::default() });
        apply_deltas(&pool, &deltas2, &new, 1).await.unwrap();

        let row = read_book_stats(&pool, 1).await.unwrap().unwrap();
        // 日維度跨日歸零重計（第二次寫入 favs/votes 增量為 0，新日歸零）
        assert_eq!(row.views_day, 1);
        assert_eq!(row.views_week, 11);
        assert_eq!(row.views_month, 11);
        assert_eq!(row.views_total, 11);
        // favs / votes：跨日歸零，但同週/同月/總計保留累加（第二次增量為 0）
        assert_eq!(row.favs_day, 0);
        assert_eq!(row.favs_week, 2);
        assert_eq!(row.favs_month, 2);
        assert_eq!(row.favs_total, 2);
        assert_eq!(row.votes_day, 0);
        assert_eq!(row.votes_week, 3);
        assert_eq!(row.votes_month, 3);
        assert_eq!(row.votes_total, 3);
    }

    #[tokio::test]
    async fn query_rankings_filters_completed() {
        let pool = mem_pool_full().await;
        let now = buckets((2026, 11, 23));
        let deltas = HashMap::from([
            ("1".to_string(), StatDelta { views: 100, ..Default::default() }), // completed
            ("2".to_string(), StatDelta { views: 90, ..Default::default() }),  // ongoing
            ("3".to_string(), StatDelta { views: 80, ..Default::default() }),  // completed
        ]);
        apply_deltas(&pool, &deltas, &now, 0).await.unwrap();

        // Seed books (book_stats.book_id references books.id).
        sqlx::query("INSERT INTO books (id, public_id, title, author, status, word_count) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
            .bind(1_i32).bind(1_i64).bind("Complete A").bind("author").bind("completed").bind(10_i64)
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO books (id, public_id, title, author, status, word_count) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
            .bind(2_i32).bind(2_i64).bind("Ongoing B").bind("author").bind("ongoing").bind(10_i64)
            .execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO books (id, public_id, title, author, status, word_count) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")
            .bind(3_i32).bind(3_i64).bind("Complete C").bind("author").bind("completed").bind(10_i64)
            .execute(&pool).await.unwrap();

        let filter = RankingFilter { status: Some("completed".to_string()), updated_within_days: None };
        let rows = query_rankings(&pool, StatMetric::Views, StatPeriod::Total, 20, &filter).await.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].metric_value, 100);
        assert_eq!(rows[1].metric_value, 80);
        assert!(rows.iter().all(|r| r.status == "completed"));

        // 無過濾：3 本都出現。
        let all = query_rankings(
            &pool,
            StatMetric::Views,
            StatPeriod::Total,
            20,
            &RankingFilter::default(),
        )
        .await
        .unwrap();
        assert_eq!(all.len(), 3);
    }

    #[tokio::test]
    async fn favs_never_negative_after_upsert() {
        let pool = mem_pool().await;
        let now = buckets((2026, 11, 23));
        let mut deltas = HashMap::new();
        deltas.insert("1".to_string(), StatDelta { favs: -1, ..Default::default() });
        apply_deltas(&pool, &deltas, &now, 0).await.unwrap();
        let row = read_book_stats(&pool, 1).await.unwrap().unwrap();
        assert_eq!(row.favs_total, 0);
    }
}
