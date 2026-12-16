//! 讀者端（前台）專用查詢
//!
//! 與 `repository.rs` 的後台查詢分開，確保：
//! - 一律過濾 `books.is_hidden = 0`、`chapters.is_hidden = 0`
//! - 只回傳有 `public_id` 的書籍（前台 URL 不暴露內部 id）
//! - 排序字串採白名單，不拼接使用者輸入
//!
//! 對應 `docs/READER_MIGRATION_PLAN.md` §10.3。

use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqlitePool;
use sqlx::FromRow;

/// 列表查詢參數（已由 handler 驗證）
#[derive(Debug, Clone)]
pub struct PublicBookFilter {
    /// 標籤 id 清單（空 = 全部；多選時符合任一個即可）
    pub tag_ids: Vec<i32>,
    /// all / ongoing / completed / completed_half_year / 7day_update / month_update
    pub status: String,
    /// hot / word_count / latest / collections
    pub sort: String,
    pub page: i32,
    pub page_size: i32,
    /// 只回傳有可見章節的書（最近更新用）
    pub has_chapters: bool,
    /// 只回傳「經典」書籍（前台緋色經典）
    pub classic_only: bool,
}

impl Default for PublicBookFilter {
    fn default() -> Self {
        Self {
            tag_ids: Vec::new(),
            status: "all".to_string(),
            sort: "hot".to_string(),
            page: 1,
            page_size: 20,
            has_chapters: false,
            classic_only: false,
        }
    }
}

/// 前台書籍的 18+ 旗標（供本機閱讀歷史等缺少旗標的資料回填）。
#[derive(Debug, Clone, FromRow, Serialize)]
pub struct BookAdultFlagRow {
    pub id: i32,
    pub public_id: Option<i64>,
    pub is_adult: bool,
}

/// 批次查詢書籍 18+ 旗標（以 public_id 或舊內部 id 皆可命中）。
pub async fn get_book_adult_flags(
    pool: &SqlitePool,
    ids: &[i64],
) -> Result<Vec<BookAdultFlagRow>, sqlx::Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    // 只拼接 "?" 佔位符，實際值全部使用 bind，無注入風險。
    let placeholders = std::iter::repeat_n("?", ids.len())
        .collect::<Vec<_>>()
        .join(",");
    let sql = format!(
        "SELECT id, public_id, is_adult FROM books WHERE public_id IN ({placeholders}) OR id IN ({placeholders})"
    );
    let mut query = sqlx::query_as::<_, BookAdultFlagRow>(&sql);
    for id in ids {
        query = query.bind(id);
    }
    for id in ids {
        query = query.bind(id);
    }
    query.fetch_all(pool).await
}

/// 前台書籍列表的扁平查詢結果（handler 再轉成 DTO）
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct PublicBookRow {
    pub id: i32,
    pub public_id: i64,
    pub title: String,
    pub author: String,
    pub cover: Option<String>,
    pub description: Option<String>,
    pub status: String,
    /// 是否為 18+ 內容（前台封面需遮罩）
    pub is_adult: bool,
    pub word_count: i64,
    pub adult_ratio_avg: i64,
    pub updated_at: String,
    pub view_count: i64,
    pub favorite_count: i64,
    pub recommend_count: i64,
    /// 第一個標籤名稱（依 sort_order）
    pub category: Option<String>,
    /// 第一個標籤 id
    pub category_tag_id: Option<i32>,
    /// 全部標籤名稱，以 char(31) 分隔
    pub tag_names: Option<String>,
    /// 最新可見章節號
    pub latest_num: Option<i32>,
    /// 最新可見章節標題
    pub latest_title: Option<String>,
    /// 最新可見章節 public_id（優先用於前端連結）
    pub latest_public_id: Option<i64>,
    /// 排行榜指標（書庫列表為 NULL）
    pub metric: Option<i64>,
}

/// 前台標籤
#[derive(Debug, Clone, FromRow)]
pub struct PublicTagRow {
    pub id: i32,
    pub name: String,
    pub group_name: String,
    pub is_featured: bool,
}

/// 組出書籍列表 SELECT。`metric_expr` 必須是固定 SQL 片段（不可來自使用者輸入）。
fn book_select(metric_expr: &str) -> String {
    format!(
        r#"
SELECT
    b.id,
    b.public_id,
    b.title,
    b.author,
    b.cover,
    b.description,
    b.status,
    b.is_adult,
    b.word_count,
    b.adult_ratio_avg,
    b.updated_at,
    b.view_count,
    b.favorite_count,
    b.recommend_count,
    (
        SELECT t.name FROM book_tags bt
        JOIN tags t ON t.id = bt.tag_id
        WHERE bt.book_id = b.id
        ORDER BY t.group_sort_order, t.sort_order, t.id
        LIMIT 1
    ) AS category,
    (
        SELECT t.id FROM book_tags bt
        JOIN tags t ON t.id = bt.tag_id
        WHERE bt.book_id = b.id
        ORDER BY t.group_sort_order, t.sort_order, t.id
        LIMIT 1
    ) AS category_tag_id,
    (
        SELECT GROUP_CONCAT(t.name, char(31)) FROM book_tags bt
        JOIN tags t ON t.id = bt.tag_id
        WHERE bt.book_id = b.id
    ) AS tag_names,
    (
        SELECT c.chapter_num FROM chapters c
        WHERE c.book_id = b.id AND c.is_hidden = 0
        ORDER BY c.chapter_num DESC
        LIMIT 1
    ) AS latest_num,
    (
        SELECT c.chapter_title FROM chapters c
        WHERE c.book_id = b.id AND c.is_hidden = 0
        ORDER BY c.chapter_num DESC
        LIMIT 1
    ) AS latest_title,
    (
        SELECT c.public_id FROM chapters c
        WHERE c.book_id = b.id AND c.is_hidden = 0
        ORDER BY c.chapter_num DESC
        LIMIT 1
    ) AS latest_public_id,
    {metric_expr} AS metric
FROM books b
WHERE b.is_hidden = 0 AND b.public_id IS NOT NULL
"#
    )
}

fn status_clause(status: &str) -> &'static str {
    match status {
        "ongoing" => " AND b.status = 'ongoing'",
        "completed" => " AND b.status = 'completed'",
        "completed_half_year" => {
            " AND b.status = 'completed' AND b.updated_at >= datetime('now', '-6 months')"
        }
        "7day_update" => " AND b.updated_at >= datetime('now', '-7 days')",
        "month_update" => " AND b.updated_at >= datetime('now', '-1 month')",
        _ => "",
    }
}

fn order_clause(sort: &str) -> &'static str {
    match sort {
        "word_count" => "b.word_count DESC, b.id DESC",
        "latest" => "b.updated_at DESC, b.id DESC",
        "collections" => "b.favorite_count DESC, b.id DESC",
        // hot（預設）
        _ => "b.view_count DESC, b.id DESC",
    }
}

/// 前台書籍列表（含總數）。
///
/// 注意：標籤條件使用 `?1..?n`；limit/offset 的編號依標籤數量而不同，
/// 因此 SQL 以 `format!` 組裝（僅拼接白名單片段與 `?` 佔位符，不拼接使用者輸入）。
pub async fn list_public_books(
    pool: &SqlitePool,
    filter: &PublicBookFilter,
) -> Result<(Vec<PublicBookRow>, i64), sqlx::Error> {
    let page = filter.page.max(1);
    let page_size = filter.page_size.clamp(1, 60);
    let offset = (page - 1) * page_size;

    let tag_count = filter.tag_ids.len();
    let mut where_sql = String::from("");
    if tag_count > 0 {
        let placeholders = (1..=tag_count)
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(",");
        where_sql.push_str(&format!(
            " AND EXISTS (SELECT 1 FROM book_tags bt2 WHERE bt2.book_id = b.id AND bt2.tag_id IN ({placeholders}))"
        ));
    }
    where_sql.push_str(status_clause(&filter.status));
    if filter.classic_only {
        where_sql.push_str(" AND b.is_classic = 1");
    }
    if filter.has_chapters {
        where_sql.push_str(
            " AND EXISTS (SELECT 1 FROM chapters c0 WHERE c0.book_id = b.id AND c0.is_hidden = 0)",
        );
    }

    let limit_ph = format!("?{}", tag_count + 1);
    let offset_ph = format!("?{}", tag_count + 2);

    let list_sql = format!(
        "{}{where_sql} ORDER BY {} LIMIT {limit_ph} OFFSET {offset_ph}",
        book_select("NULL"),
        order_clause(&filter.sort)
    );

    let mut query = sqlx::query_as::<_, PublicBookRow>(&list_sql);
    for tag_id in &filter.tag_ids {
        query = query.bind(tag_id);
    }
    let rows = query.bind(page_size).bind(offset).fetch_all(pool).await?;

    let count_sql = format!(
        "SELECT COUNT(*) FROM books b WHERE b.is_hidden = 0 AND b.public_id IS NOT NULL{where_sql}"
    );
    let mut count_query = sqlx::query_scalar::<_, i64>(&count_sql);
    for tag_id in &filter.tag_ids {
        count_query = count_query.bind(tag_id);
    }
    let total = count_query.fetch_one(pool).await?;

    Ok((rows, total))
}

/// 依內部 id 取得單一前台書籍（hidden / 無 public_id 一律視為不存在）。
pub async fn get_public_book_by_id(
    pool: &SqlitePool,
    book_id: i32,
) -> Result<Option<PublicBookRow>, sqlx::Error> {
    let sql = format!("{} AND b.id = ?1", book_select("NULL"));
    sqlx::query_as::<_, PublicBookRow>(&sql)
        .bind(book_id)
        .fetch_optional(pool)
        .await
}

/// 依 public_id 取得單一前台書籍。
pub async fn get_public_book_by_public_id(
    pool: &SqlitePool,
    public_id: i64,
) -> Result<Option<PublicBookRow>, sqlx::Error> {
    let sql = format!("{} AND b.public_id = ?1", book_select("NULL"));
    sqlx::query_as::<_, PublicBookRow>(&sql)
        .bind(public_id)
        .fetch_optional(pool)
        .await
}

/// 依共享標籤找出相關書籍（排除自己）。
pub async fn list_public_related(
    pool: &SqlitePool,
    book_id: i32,
    limit: i32,
) -> Result<Vec<PublicBookRow>, sqlx::Error> {
    let sql = format!(
        "{} AND b.id != ?1 AND EXISTS ( \
            SELECT 1 FROM book_tags bt \
            WHERE bt.book_id = b.id AND bt.tag_id IN \
              (SELECT tag_id FROM book_tags WHERE book_id = ?1) \
         ) ORDER BY b.view_count DESC, b.id DESC LIMIT ?2",
        book_select("NULL")
    );
    sqlx::query_as::<_, PublicBookRow>(&sql)
        .bind(book_id)
        .bind(limit.clamp(1, 30))
        .fetch_all(pool)
        .await
}

/// 產生 `?1,?2,...` 形式的編號佔位符（僅供內部固定 SQL 片段使用）。
fn numbered_placeholders(count: usize, offset: usize) -> String {
    (1..=count)
        .map(|index| format!("?{}", index + offset))
        .collect::<Vec<_>>()
        .join(",")
}

/// 讀者閱讀訊號（`progress` 為全書進度 0–100，`age_days` 由 SQLite 計算）。
#[derive(Debug, Clone, FromRow)]
pub struct ReadingSignalRow {
    pub book_id: i32,
    pub progress: i32,
    pub age_days: f64,
}

/// 讀者書架訊號。
#[derive(Debug, Clone, FromRow)]
pub struct ShelfSignalRow {
    pub book_id: i32,
    pub age_days: f64,
}

/// 近期閱讀紀錄（依最後閱讀時間遞減）。
///
/// `limit` 同時作為「排除已讀」的上限；SQLite 參數上限約 999，
/// 因此最多回傳 900 筆，足夠覆蓋一般讀者。
pub async fn list_reading_signals(
    pool: &SqlitePool,
    user_id: i32,
    limit: i32,
) -> Result<Vec<ReadingSignalRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT book_id, progress, \
         (julianday('now') - julianday(last_read_at)) AS age_days \
         FROM reading_history WHERE user_id = ?1 \
         ORDER BY last_read_at DESC LIMIT ?2",
    )
    .bind(user_id)
    .bind(limit.clamp(1, 900))
    .fetch_all(pool)
    .await
}

/// 書架訊號（依加入時間遞減）。
pub async fn list_bookshelf_signals(
    pool: &SqlitePool,
    user_id: i32,
    limit: i32,
) -> Result<Vec<ShelfSignalRow>, sqlx::Error> {
    sqlx::query_as(
        "SELECT book_id, \
         (julianday('now') - julianday(created_at)) AS age_days \
         FROM book_shelves WHERE user_id = ?1 \
         ORDER BY created_at DESC LIMIT ?2",
    )
    .bind(user_id)
    .bind(limit.clamp(1, 900))
    .fetch_all(pool)
    .await
}

/// 依內部 id 批次載入前台可見書籍（順序不保證，由呼叫端自行對應）。
pub async fn list_public_books_by_ids(
    pool: &SqlitePool,
    ids: &[i32],
) -> Result<Vec<PublicBookRow>, sqlx::Error> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = numbered_placeholders(ids.len(), 0);
    let sql = format!(
        "{} AND b.id IN ({placeholders})",
        book_select("NULL")
    );
    let mut query = sqlx::query_as::<_, PublicBookRow>(&sql);
    for id in ids {
        query = query.bind(id);
    }
    query.fetch_all(pool).await
}

/// 依「與種子書共用的標籤數」召回候選書，並排除已讀／已收藏。
///
/// 僅用於候選召回；最終分數由 `crate::recommendation` 在記憶體計算。
pub async fn recall_public_books_by_tags(
    pool: &SqlitePool,
    seed_ids: &[i32],
    exclude_ids: &[i32],
    limit: i32,
) -> Result<Vec<PublicBookRow>, sqlx::Error> {
    if seed_ids.is_empty() {
        return Ok(Vec::new());
    }

    let seed_placeholders = numbered_placeholders(seed_ids.len(), 0);
    let mut sql = format!(
        "{} AND EXISTS ( \
            SELECT 1 FROM book_tags btx \
            WHERE btx.book_id = b.id AND btx.tag_id IN \
              (SELECT tag_id FROM book_tags WHERE book_id IN ({seed_placeholders})) \
         )",
        book_select("NULL")
    );

    if !exclude_ids.is_empty() {
        let exclude_placeholders = numbered_placeholders(exclude_ids.len(), seed_ids.len());
        sql.push_str(&format!(" AND b.id NOT IN ({exclude_placeholders})"));
    }

    let limit_index = seed_ids.len() + exclude_ids.len() + 1;
    sql.push_str(&format!(
        " ORDER BY ( \
            SELECT COUNT(*) FROM book_tags btc \
            WHERE btc.book_id = b.id AND btc.tag_id IN \
              (SELECT tag_id FROM book_tags WHERE book_id IN ({seed_placeholders})) \
          ) DESC, b.view_count DESC, b.id DESC LIMIT ?{limit_index}"
    ));

    let mut query = sqlx::query_as::<_, PublicBookRow>(&sql);
    for id in seed_ids {
        query = query.bind(id);
    }
    for id in exclude_ids {
        query = query.bind(id);
    }
    query
        .bind(limit.clamp(1, 300))
        .fetch_all(pool)
        .await
}

/// 前台全文檢索（書名／作者／作品簡介／標籤），以 FTS5 比對。
pub async fn search_public_books(
    pool: &SqlitePool,
    keyword: &str,
    page: i32,
    page_size: i32,
) -> Result<(Vec<PublicBookRow>, i64), sqlx::Error> {
    let page = page.max(1);
    let page_size = page_size.clamp(1, 60);
    let offset = (page - 1) * page_size;
    let match_query = crate::db::search::build_match_query(keyword);
    if match_query.is_empty() {
        return Ok((Vec::new(), 0));
    }

    let where_sql =
        " AND b.id IN (SELECT book_id FROM books_fts WHERE books_fts MATCH ?1)";

    let list_sql = format!(
        "{}{where_sql} ORDER BY b.view_count DESC, b.id DESC LIMIT ?2 OFFSET ?3",
        book_select("NULL")
    );
    let rows = sqlx::query_as::<_, PublicBookRow>(&list_sql)
        .bind(&match_query)
        .bind(page_size)
        .bind(offset)
        .fetch_all(pool)
        .await?;

    let count_sql = format!(
        "SELECT COUNT(*) FROM books b WHERE b.is_hidden = 0 AND b.public_id IS NOT NULL{where_sql}"
    );
    let total = sqlx::query_scalar::<_, i64>(&count_sql)
        .bind(&match_query)
        .fetch_one(pool)
        .await?;

    Ok((rows, total))
}

/// 前台會員資料更新。
#[derive(Debug, Clone)]
pub struct MemberProfileUpdate {
    pub nickname: Option<String>,
    pub email: Option<String>,
    pub avatar_url: Option<String>,
    pub show_adult_covers: Option<bool>,
}

/// 更新會員個人資料。
pub async fn update_member_profile(
    pool: &SqlitePool,
    id: i32,
    update: &MemberProfileUpdate,
) -> Result<MemberRow, sqlx::Error> {
    let sql = format!(
        "UPDATE users SET \
           nickname = COALESCE(?1, nickname), \
           email = COALESCE(?2, email), \
           avatar_url = COALESCE(?3, avatar_url), \
           show_adult_covers = COALESCE(?4, show_adult_covers), \
           updated_at = datetime('now') \
         WHERE id = ?5 RETURNING {MEMBER_COLUMNS}"
    );
    sqlx::query_as::<_, MemberRow>(&sql)
        .bind(update.nickname.as_deref())
        .bind(update.email.as_deref())
        .bind(update.avatar_url.as_deref())
        .bind(update.show_adult_covers)
        .bind(id)
        .fetch_one(pool)
        .await
}

/// 記錄／更新閱讀歷史（冪等：同一 book_id 只保留一筆，進度取最大）。
pub async fn upsert_reading_history(
    pool: &SqlitePool,
    user_id: i32,
    book_id: i32,
    chapter_num: i32,
    progress: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO reading_history (user_id, book_id, chapter_num, progress, last_read_at) \
         VALUES (?1, ?2, ?3, ?4, datetime('now')) \
         ON CONFLICT(user_id, book_id) DO UPDATE SET \
           chapter_num = excluded.chapter_num, \
           progress = excluded.progress, \
           last_read_at = datetime('now')",
    )
    .bind(user_id)
    .bind(book_id)
    .bind(chapter_num)
    .bind(progress.clamp(0, 100))
    .execute(pool)
    .await?;
    Ok(())
}

/// 閱讀歷史清單（書籍 + 進度）。
#[derive(Debug, Clone, FromRow)]
pub struct MemberHistoryRow {
    #[sqlx(flatten)]
    pub book: PublicBookRow,
    pub chapter_num: i32,
    pub chapter_title: String,
    pub progress: i32,
    pub last_read_at: String,
}

pub async fn list_reading_history(
    pool: &SqlitePool,
    user_id: i32,
    limit: i32,
    offset: i32,
) -> Result<(Vec<MemberHistoryRow>, i64), sqlx::Error> {
    let limit = limit.clamp(1, 60);
    let offset = offset.max(0);

    let sql = format!(
        "SELECT pb.*, h.chapter_num, h.progress, h.last_read_at, \
                COALESCE((SELECT c.chapter_title FROM chapters c \
                          WHERE c.book_id = h.book_id AND c.chapter_num = h.chapter_num \
                            AND c.is_hidden = 0), '') AS chapter_title \
         FROM ({}) pb \
         JOIN reading_history h ON h.book_id = pb.id \
         WHERE h.user_id = ?1 \
         ORDER BY h.last_read_at DESC, h.id DESC \
         LIMIT ?2 OFFSET ?3",
        book_select("NULL")
    );

    let rows = sqlx::query_as::<_, MemberHistoryRow>(&sql)
        .bind(user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;

    let total =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM reading_history WHERE user_id = ?1")
            .bind(user_id)
            .fetch_one(pool)
            .await?;

    Ok((rows, total))
}

/// 書架中的書籍（含加入時間與最後閱讀進度）。
#[derive(Debug, Clone, FromRow)]
pub struct MemberBookshelfRow {
    #[sqlx(flatten)]
    pub book: PublicBookRow,
    pub added_at: String,
    pub last_chapter_num: Option<i32>,
    pub last_chapter_title: Option<String>,
    pub last_progress: Option<i32>,
}

pub async fn list_member_bookshelf(
    pool: &SqlitePool,
    user_id: i32,
    limit: i32,
    offset: i32,
) -> Result<(Vec<MemberBookshelfRow>, i64), sqlx::Error> {
    let limit = limit.clamp(1, 60);
    let offset = offset.max(0);

    let sql = format!(
        "SELECT pb.*, bs.created_at AS added_at, \
                (SELECT h.chapter_num FROM reading_history h \
                  WHERE h.user_id = ?1 AND h.book_id = pb.id) AS last_chapter_num, \
                (SELECT c.chapter_title FROM reading_history h \
                   JOIN chapters c ON c.book_id = h.book_id AND c.chapter_num = h.chapter_num \
                  WHERE h.user_id = ?1 AND h.book_id = pb.id AND c.is_hidden = 0) AS last_chapter_title, \
                (SELECT h.progress FROM reading_history h \
                  WHERE h.user_id = ?1 AND h.book_id = pb.id) AS last_progress \
         FROM ({}) pb \
         JOIN book_shelves bs ON bs.book_id = pb.id \
         WHERE bs.user_id = ?1 \
         ORDER BY bs.id DESC \
         LIMIT ?2 OFFSET ?3",
        book_select("NULL")
    );

    let rows = sqlx::query_as::<_, MemberBookshelfRow>(&sql)
        .bind(user_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;

    let total =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM book_shelves WHERE user_id = ?1")
            .bind(user_id)
            .fetch_one(pool)
            .await?;

    Ok((rows, total))
}

pub async fn delete_reading_history(
    pool: &SqlitePool,
    user_id: i32,
    book_id: i32,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM reading_history WHERE user_id = ?1 AND book_id = ?2")
        .bind(user_id)
        .bind(book_id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// 訊息列表。
#[derive(Debug, Clone, FromRow)]
pub struct MessageRow {
    pub id: i32,
    pub msg_type: String,
    pub type_label: String,
    pub type_color: String,
    pub title: String,
    pub content: String,
    pub is_read: bool,
    pub created_at: String,
    pub is_broadcast: bool,
}

pub async fn list_messages(
    pool: &SqlitePool,
    user_id: i32,
    limit: i32,
    offset: i32,
) -> Result<(Vec<MessageRow>, i64), sqlx::Error> {
    let limit = limit.clamp(1, 60);
    let offset = offset.max(0);

    let rows = sqlx::query_as::<_, MessageRow>(
        "SELECT m.id, \
                m.type AS msg_type, \
                m.type AS type_label, \
                '#3b82f6' AS type_color, \
                m.title, m.content, \
                CASE WHEN m.user_id IS NULL THEN COALESCE(s.is_read, 0) ELSE m.is_read END AS is_read, \
                m.created_at, \
                (m.user_id IS NULL) AS is_broadcast \
         FROM messages m \
         LEFT JOIN message_user_states s \
                ON s.message_id = m.id AND s.user_id = ?1 \
         WHERE (m.user_id = ?1 OR m.user_id IS NULL) \
           AND COALESCE(s.is_deleted, 0) = 0 \
         ORDER BY m.created_at DESC, m.id DESC \
         LIMIT ?2 OFFSET ?3",
    )
    .bind(user_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let total = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM messages m \
         LEFT JOIN message_user_states s \
                ON s.message_id = m.id AND s.user_id = ?1 \
         WHERE (m.user_id = ?1 OR m.user_id IS NULL) \
           AND COALESCE(s.is_deleted, 0) = 0",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;

    Ok((rows, total))
}

/// 查詢訊息的擁有者：`None` = 不存在；`Some(None)` = 群發；`Some(Some(id))` = 指定會員。
async fn message_owner(
    pool: &SqlitePool,
    message_id: i32,
) -> Result<Option<Option<i32>>, sqlx::Error> {
    sqlx::query_scalar::<_, Option<i32>>("SELECT user_id FROM messages WHERE id = ?1")
        .bind(message_id)
        .fetch_optional(pool)
        .await
}

pub async fn mark_message_read(
    pool: &SqlitePool,
    user_id: i32,
    message_id: i32,
) -> Result<bool, sqlx::Error> {
    match message_owner(pool, message_id).await? {
        None => Ok(false),
        Some(None) => {
            // 群發：只更新此會員的狀態
            sqlx::query(
                "INSERT INTO message_user_states (user_id, message_id, is_read, is_deleted, updated_at) \
                 VALUES (?1, ?2, 1, 0, datetime('now')) \
                 ON CONFLICT(user_id, message_id) DO UPDATE SET \
                   is_read = 1, updated_at = datetime('now')",
            )
            .bind(user_id)
            .bind(message_id)
            .execute(pool)
            .await?;
            Ok(true)
        }
        Some(Some(owner_id)) if owner_id == user_id => {
            let result = sqlx::query("UPDATE messages SET is_read = 1 WHERE id = ?1 AND user_id = ?2")
                .bind(message_id)
                .bind(user_id)
                .execute(pool)
                .await?;
            Ok(result.rows_affected() > 0)
        }
        Some(Some(_)) => Ok(false),
    }
}

pub async fn delete_message(
    pool: &SqlitePool,
    user_id: i32,
    message_id: i32,
) -> Result<bool, sqlx::Error> {
    match message_owner(pool, message_id).await? {
        None => Ok(false),
        Some(None) => {
            // 群發：只解除與此會員的關聯，管理員仍保留原始訊息
            sqlx::query(
                "INSERT INTO message_user_states (user_id, message_id, is_read, is_deleted, updated_at) \
                 VALUES (?1, ?2, 1, 1, datetime('now')) \
                 ON CONFLICT(user_id, message_id) DO UPDATE SET \
                   is_deleted = 1, is_read = 1, updated_at = datetime('now')",
            )
            .bind(user_id)
            .bind(message_id)
            .execute(pool)
            .await?;
            Ok(true)
        }
        Some(Some(owner_id)) if owner_id == user_id => {
            let result = sqlx::query("DELETE FROM messages WHERE id = ?1 AND user_id = ?2")
                .bind(message_id)
                .bind(user_id)
                .execute(pool)
                .await?;
            Ok(result.rows_affected() > 0)
        }
        Some(Some(_)) => Ok(false),
    }
}

/// 用戶投稿（推薦好書）。
#[derive(Debug, Clone, FromRow)]
pub struct RecommendationRow {
    pub id: i32,
    pub user_id: Option<i32>,
    pub title: String,
    pub author: String,
    pub description: Option<String>,
    pub source_url: Option<String>,
    pub status: String,
    pub created_at: String,
}

pub async fn create_recommendation(
    pool: &SqlitePool,
    user_id: Option<i32>,
    title: &str,
    author: &str,
    description: Option<&str>,
    source_url: Option<&str>,
) -> Result<RecommendationRow, sqlx::Error> {
    sqlx::query_as::<_, RecommendationRow>(
        "INSERT INTO book_recommendations (user_id, title, author, description, source_url) \
         VALUES (?1, ?2, ?3, ?4, ?5) RETURNING *",
    )
    .bind(user_id)
    .bind(title)
    .bind(author)
    .bind(description)
    .bind(source_url)
    .fetch_one(pool)
    .await
}

pub async fn list_recommendations(
    pool: &SqlitePool,
    status: Option<&str>,
    limit: i32,
    offset: i32,
) -> Result<(Vec<RecommendationRow>, i64), sqlx::Error> {
    let limit = limit.clamp(1, 60);
    let offset = offset.max(0);

    let (rows, total) = match status {
        Some(s) => {
            let rows = sqlx::query_as::<_, RecommendationRow>(
                "SELECT * FROM book_recommendations WHERE status = ?1 ORDER BY created_at DESC LIMIT ?2 OFFSET ?3",
            )
            .bind(s)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            let total = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM book_recommendations WHERE status = ?1",
            )
            .bind(s)
            .fetch_one(pool)
            .await?;
            (rows, total)
        }
        None => {
            let rows = sqlx::query_as::<_, RecommendationRow>(
                "SELECT * FROM book_recommendations ORDER BY created_at DESC LIMIT ?1 OFFSET ?2",
            )
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            let total = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM book_recommendations")
                .fetch_one(pool)
                .await?;
            (rows, total)
        }
    };

    Ok((rows, total))
}

/// 前台標籤列表。
///
/// `featured_only = true` 只回傳精選標籤；否則回傳所有已啟用標籤。
/// 兩者皆依 `group_sort_order, group_name, sort_order, id` 排序，方便 handler 連續分組。
pub async fn list_public_tags(
    pool: &SqlitePool,
    featured_only: bool,
) -> Result<Vec<PublicTagRow>, sqlx::Error> {
    let sql = if featured_only {
        "SELECT id, name, group_name, is_featured FROM tags \
         WHERE is_enabled = 1 AND is_featured = 1 \
         ORDER BY group_sort_order, group_name, sort_order, id"
    } else {
        "SELECT id, name, group_name, is_featured FROM tags \
         WHERE is_enabled = 1 \
         ORDER BY group_sort_order, group_name, sort_order, id"
    };
    sqlx::query_as::<_, PublicTagRow>(sql).fetch_all(pool).await
}

/// 前台會員（users 表；與 admin_users 分離）
#[derive(Debug, Clone, FromRow)]
pub struct MemberRow {
    pub id: i32,
    pub username: String,
    pub password_hash: String,
    pub email: Option<String>,
    pub nickname: Option<String>,
    pub avatar_url: Option<String>,
    pub created_at: String,
    pub status: String,
    /// 是否全部顯示 18+ 封面
    pub show_adult_covers: bool,
}

const MEMBER_COLUMNS: &str =
    "id, username, password_hash, email, nickname, avatar_url, created_at, status, show_adult_covers";

/// 依帳號查詢會員（登入用，含 password_hash）。
pub async fn get_member_by_username(
    pool: &SqlitePool,
    username: &str,
) -> Result<Option<MemberRow>, sqlx::Error> {
    let sql = format!("SELECT {MEMBER_COLUMNS} FROM users WHERE username = ?1");
    sqlx::query_as::<_, MemberRow>(&sql)
        .bind(username)
        .fetch_optional(pool)
        .await
}

/// 依 ID 查詢會員（session / extractor 用）。
pub async fn get_member_by_id(
    pool: &SqlitePool,
    id: i32,
) -> Result<Option<MemberRow>, sqlx::Error> {
    let sql = format!("SELECT {MEMBER_COLUMNS} FROM users WHERE id = ?1");
    sqlx::query_as::<_, MemberRow>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// 建立會員帳號。
pub async fn create_member(
    pool: &SqlitePool,
    username: &str,
    password_hash: &str,
    email: Option<&str>,
    nickname: Option<&str>,
) -> Result<MemberRow, sqlx::Error> {
    let sql = format!(
        "INSERT INTO users (username, password_hash, email, nickname) \
         VALUES (?1, ?2, ?3, ?4) RETURNING {MEMBER_COLUMNS}"
    );
    sqlx::query_as::<_, MemberRow>(&sql)
        .bind(username)
        .bind(password_hash)
        .bind(email)
        .bind(nickname)
        .fetch_one(pool)
        .await
}

/// 更新最後登入時間。
pub async fn touch_member_login(pool: &SqlitePool, id: i32) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE users SET last_login_at = datetime('now') WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// 前台排行榜。
///
/// `rank_type`：`recommend`（推薦數）、`new`（最新建立）、`click`（點擊數）、
/// `completed`（完結作品人氣）。
/// `period`：`weekly` / `monthly` / `all`。
///
/// 期間定義（目前計數器為累計值，無法回溯每日增量）：
/// - `new`：以 `books.created_at` 落在期間內視為新書。
/// - 其餘榜單：期間內有「可見章節更新」的書才列入，再依累計指標排序。
pub async fn list_public_rankings(
    pool: &SqlitePool,
    rank_type: &str,
    period: &str,
    page: i32,
    page_size: i32,
) -> Result<(Vec<PublicBookRow>, i64), sqlx::Error> {
    let page = page.max(1);
    let page_size = page_size.clamp(1, 60);
    let offset = (page - 1) * page_size;

    let (metric_expr, order_sql) = match rank_type {
        "recommend" => ("b.recommend_count", "b.recommend_count DESC, b.id DESC"),
        "click" => ("b.view_count", "b.view_count DESC, b.id DESC"),
        "completed" => ("b.view_count", "b.view_count DESC, b.id DESC"),
        // new
        _ => ("b.view_count", "b.created_at DESC, b.id DESC"),
    };

    let mut where_sql = String::new();
    if rank_type == "completed" {
        where_sql.push_str(" AND b.status = 'completed'");
    }

    let delta = match period {
        "weekly" => Some("-7 days"),
        "monthly" => Some("-1 month"),
        _ => None,
    };
    if let Some(delta) = delta {
        if rank_type == "new" {
            where_sql.push_str(&format!(" AND b.created_at >= datetime('now', '{delta}')"));
        } else {
            where_sql.push_str(&format!(
                " AND EXISTS (SELECT 1 FROM chapters c WHERE c.book_id = b.id \
                 AND c.is_hidden = 0 AND c.created_at >= datetime('now', '{delta}'))"
            ));
        }
    }

    let list_sql = format!(
        "{}{where_sql} ORDER BY {order_sql} LIMIT ?1 OFFSET ?2",
        book_select(metric_expr)
    );
    let rows = sqlx::query_as::<_, PublicBookRow>(&list_sql)
        .bind(page_size)
        .bind(offset)
        .fetch_all(pool)
        .await?;

    let count_sql = format!(
        "SELECT COUNT(*) FROM books b WHERE b.is_hidden = 0 AND b.public_id IS NOT NULL{where_sql}"
    );
    let total = sqlx::query_scalar::<_, i64>(&count_sql)
        .fetch_one(pool)
        .await?;

    Ok((rows, total))
}

/// 依 ID 取得單筆推薦投稿。
pub async fn get_recommendation(
    pool: &SqlitePool,
    id: i32,
) -> Result<Option<RecommendationRow>, sqlx::Error> {
    sqlx::query_as::<_, RecommendationRow>(
        "SELECT * FROM book_recommendations WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}
