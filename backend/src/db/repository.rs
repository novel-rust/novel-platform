//! 資料庫讀寫操作抽象層（Repository）
//!
//! 封裝對 SQLite 的共用查詢與異動，供 API handler 呼叫。

use crate::content_auditor::AdultContentStats;
use crate::db::models::*;
use argon2::password_hash::PasswordVerifier;
use argon2::Argon2;
use sqlx::sqlite::SqlitePool;
use sqlx::Row;
use sqlx::Sqlite;

// ---------------------------------------------------------------------------
// public_id 質數乘法混淆（Multiplicative Hashing / Skip32 概念）
// ---------------------------------------------------------------------------

/// 模數：10 位質數（小於 10^10），使 public_id 為 10 位以內正整數。
const PUBLIC_ID_MOD: i64 = 9_999_999_973;
/// 乘數質數：與 MOD 互質，使 id -> public_id 在 id < MOD 範圍內為一對一排列，無碰撞。
const PUBLIC_ID_PRIME: i64 = 2_654_435_769;

/// 依內部 id 產生 public_id（10 位以內數字）。
/// 公式：public_id = (id * PRIME) % MOD
/// 因為 PRIME 與 MOD 互質，且 id 從 1 連續遞增且遠小於 MOD，
/// 映射為一對一，不同 id 絕不會產生相同 public_id。
pub fn generate_public_id(id: i32) -> i64 {
    ((id as i64).wrapping_mul(PUBLIC_ID_PRIME) % PUBLIC_ID_MOD)
}

/// 檢查指定 public_id 是否已被佔用（`table` 僅限內部白名單 "books" / "chapters"）。
async fn public_id_taken(
    pool: &SqlitePool,
    table: &str,
    public_id: i64,
) -> Result<bool, sqlx::Error> {
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE public_id = ?1");
    let count: i64 = sqlx::query_scalar(&sql)
        .bind(public_id)
        .fetch_one(pool)
        .await?;
    Ok(count > 0)
}

/// 為指定 id 配置一個未被佔用的 public_id。
///
/// 先以 `generate_public_id(id)` 為候選值；若該值已被其他資料列使用（例如資料
/// 匯入後 id 重新編號，導致理論映射與既有 public_id 不一致），則線性探測下一個
/// 候選值，直到找到空位為止。
async fn allocate_public_id(
    pool: &SqlitePool,
    table: &str,
    id: i32,
) -> Result<i64, sqlx::Error> {
    let mut candidate = generate_public_id(id);
    for _ in 0..1_000_000u32 {
        if !public_id_taken(pool, table, candidate).await? {
            return Ok(candidate);
        }
        candidate = (candidate + 1) % PUBLIC_ID_MOD;
        if candidate == 0 {
            candidate = 1;
        }
    }
    Err(sqlx::Error::Protocol(
        "failed to allocate a unique public_id".to_string(),
    ))
}

/// 回填既有資料的 public_id（遷移後舊記錄為 NULL）。
/// 以 `allocate_public_id` 配置，避免與匯入資料的既有 public_id 碰撞。
pub async fn ensure_public_ids(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    // 書籍
    let books: Vec<Book> = sqlx::query_as::<_, Book>("SELECT id, public_id, title, author, cover, description, status, is_hidden, is_adult, is_classic, word_count, adult_ratio_avg, favorite_count, view_count, recommend_count, created_at, updated_at FROM books WHERE public_id IS NULL")
        .fetch_all(pool)
        .await?;
    for book in books {
        let pid = allocate_public_id(pool, "books", book.id).await?;
        sqlx::query("UPDATE books SET public_id = ?1 WHERE id = ?2")
            .bind(pid)
            .bind(book.id)
            .execute(pool)
            .await?;
    }

    // 章節
    let chapters: Vec<Chapter> =
        sqlx::query_as::<_, Chapter>("SELECT * FROM chapters WHERE public_id IS NULL")
            .fetch_all(pool)
            .await?;
    for chapter in chapters {
        let pid = allocate_public_id(pool, "chapters", chapter.id).await?;
        sqlx::query("UPDATE chapters SET public_id = ?1 WHERE id = ?2")
            .bind(pid)
            .bind(chapter.id)
            .execute(pool)
            .await?;
    }

    Ok(())
}

/// 依 public_id 查詢書籍
pub async fn get_book_by_public_id(
    pool: &SqlitePool,
    public_id: i64,
) -> Result<Option<Book>, sqlx::Error> {
    sqlx::query_as::<_, Book>("SELECT id, public_id, title, author, cover, description, status, is_hidden, is_adult, is_classic, word_count, adult_ratio_avg, favorite_count, view_count, recommend_count, created_at, updated_at FROM books WHERE public_id = ?1")
        .bind(public_id)
        .fetch_optional(pool)
        .await
}

/// 依 public_id 或 內部 id 查詢書籍（向下相容舊 id URL）。
/// 先嘗試 public_id，miss 則依 id 查詢。
pub async fn resolve_book_by_ident(
    pool: &SqlitePool,
    ident: i64,
) -> Result<Option<Book>, sqlx::Error> {
    if let Some(book) = get_book_by_public_id(pool, ident).await? {
        return Ok(Some(book));
    }
    // ident 可能為舊內部 id（i32 可安全轉 i64）
    get_book_by_id(pool, ident as i32).await
}

/// 依 public_id 查詢章節（需同時指定所屬書籍 ident）。
pub async fn get_chapter_by_public_id(
    pool: &SqlitePool,
    book_ident: i64,
    chapter_public_id: i64,
) -> Result<Option<Chapter>, sqlx::Error> {
    // 先解析所屬書籍的實際 book_id
    let book = resolve_book_by_ident(pool, book_ident).await?;
    let book_id = match book {
        Some(b) => b.id,
        None => return Ok(None),
    };
    sqlx::query_as::<_, Chapter>("SELECT * FROM chapters WHERE book_id = ?1 AND public_id = ?2")
        .bind(book_id)
        .bind(chapter_public_id)
        .fetch_optional(pool)
        .await
}

/// 依書籍 ident（public_id 或 id）與章節號查詢章節（向下相容）。
pub async fn resolve_chapter_by_ident(
    pool: &SqlitePool,
    book_ident: i64,
    chapter_num: i32,
) -> Result<Option<Chapter>, sqlx::Error> {
    let book = resolve_book_by_ident(pool, book_ident).await?;
    let book_id = match book {
        Some(b) => b.id,
        None => return Ok(None),
    };
    get_chapter_by_num(pool, book_id, chapter_num).await
}

/// 取得書籍列表（支援分頁）
pub async fn list_books(
    pool: &SqlitePool,
    limit: i32,
    offset: i32,
) -> Result<Vec<Book>, sqlx::Error> {
    sqlx::query_as::<_, Book>("SELECT id, public_id, title, author, cover, description, status, is_hidden, is_adult, is_classic, word_count, adult_ratio_avg, favorite_count, view_count, recommend_count, created_at, updated_at FROM books ORDER BY updated_at DESC LIMIT ?1 OFFSET ?2")
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}

/// 依 ID 查詢書籍
pub async fn get_book_by_id(pool: &SqlitePool, id: i32) -> Result<Option<Book>, sqlx::Error> {
    sqlx::query_as::<_, Book>("SELECT id, public_id, title, author, cover, description, status, is_hidden, is_adult, is_classic, word_count, adult_ratio_avg, favorite_count, view_count, recommend_count, created_at, updated_at FROM books WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// 新增書籍（自動依內部 id 產生 public_id）
pub async fn create_book(
    pool: &SqlitePool,
    title: &str,
    author: &str,
    cover: Option<&str>,
    description: Option<&str>,
    status: &str,
    is_adult: bool,
) -> Result<Book, sqlx::Error> {
    let row = sqlx::query_as::<_, Book>(
        "INSERT INTO books (title, author, cover, description, status, is_adult, word_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
         RETURNING id, public_id, title, author, cover, description, status, is_hidden, is_adult, is_classic, word_count, adult_ratio_avg, favorite_count, view_count, recommend_count, created_at, updated_at",
    )
    .bind(title)
    .bind(author)
    .bind(cover)
    .bind(description)
    .bind(status)
    .bind(is_adult)
    .fetch_one(pool)
    .await?;

    // 依剛插入的 id 產生 public_id 並回寫（自動避開既有 public_id）
    let public_id = allocate_public_id(pool, "books", row.id).await?;
    sqlx::query("UPDATE books SET public_id = ?1 WHERE id = ?2")
        .bind(public_id)
        .bind(row.id)
        .execute(pool)
        .await?;

    crate::db::search::refresh_book_fts(pool, row.id).await?;

    get_book_by_id(pool, row.id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)
}

/// 重新計算並更新指定書籍的字數與成人內容加權平均。
/// 每章增改刪除後呼叫，確保 books.word_count / adult_ratio_avg 與章節一致。
pub async fn recalc_book_word_count(pool: &SqlitePool, book_id: i32) -> Result<(), sqlx::Error> {
    let (total, adult_effective, effective): (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(SUM(word_count), 0),
                COALESCE(SUM(adult_effective_char_count), 0),
                COALESCE(SUM(effective_char_count), 0)
         FROM chapters WHERE book_id = ?1",
    )
    .bind(book_id)
    .fetch_one(pool)
    .await?;

    let adult_ratio_avg = if effective > 0 {
        (((adult_effective as f64 / effective as f64) * 100.0).round() as i64).clamp(0, 100)
    } else {
        0
    };

    sqlx::query("UPDATE books SET word_count = ?1, adult_ratio_avg = ?2 WHERE id = ?3")
        .bind(total)
        .bind(adult_ratio_avg)
        .bind(book_id)
        .execute(pool)
        .await?;

    Ok(())
}

/// 章節內容新增／編輯後，更新書籍的「更新時間」。
/// 書籍資訊（書名／封面／狀態／18+ 等）的後台編輯不應呼叫此函式。
pub async fn touch_book_updated_at(pool: &SqlitePool, book_id: i32) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE books SET updated_at = datetime('now') WHERE id = ?1")
        .bind(book_id)
        .execute(pool)
        .await?;
    Ok(())
}

/// 批次重新計算全部書籍的字數與成人內容加權平均（啟動時回填既有資料）。
pub async fn recalc_all_books_word_count(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE books SET
            word_count = COALESCE((
                SELECT SUM(c.word_count) FROM chapters c WHERE c.book_id = books.id
            ), 0),
            adult_ratio_avg = COALESCE((
                SELECT CASE
                    WHEN SUM(c.effective_char_count) > 0
                    THEN CAST(ROUND(
                        SUM(c.adult_effective_char_count) * 100.0 / SUM(c.effective_char_count)
                    ) AS INTEGER)
                    ELSE 0
                END
                FROM chapters c WHERE c.book_id = books.id
            ), 0)",
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// 更新書籍資訊
pub async fn update_book(
    pool: &SqlitePool,
    id: i32,
    title: Option<&str>,
    author: Option<&str>,
    cover: Option<&str>,
    description: Option<&str>,
    status: Option<&str>,
    is_hidden: Option<bool>,
    is_adult: Option<bool>,
    is_classic: Option<bool>,
) -> Result<Book, sqlx::Error> {
    // 先取得現有資料，再進行部分更新
    let book = get_book_by_id(pool, id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)?;

    let title = title.unwrap_or(&book.title);
    let author = author.unwrap_or(&book.author);
    let cover = cover.or(book.cover.as_deref());
    let description = description.or(book.description.as_deref());
    let status = status.unwrap_or(&book.status);
    let is_hidden = is_hidden.unwrap_or(book.is_hidden);
    let is_adult = is_adult.unwrap_or(book.is_adult);
    let is_classic = is_classic.unwrap_or(book.is_classic);

    let row = sqlx::query_as::<_, Book>(
        "UPDATE books SET title = ?1, author = ?2, cover = ?3, description = ?4,
         status = ?5, is_hidden = ?6, is_adult = ?7, is_classic = ?8
         WHERE id = ?9
         RETURNING id, public_id, title, author, cover, description, status, is_hidden, is_adult, is_classic, word_count, adult_ratio_avg, favorite_count, view_count, recommend_count, created_at, updated_at",
    )
    .bind(title)
    .bind(author)
    .bind(cover)
    .bind(description)
    .bind(status)
    .bind(is_hidden)
    .bind(is_adult)
    .bind(is_classic)
    .bind(id)
    .fetch_one(pool)
    .await?;

    crate::db::search::refresh_book_fts(pool, row.id).await?;

    Ok(row)
}

/// 刪除書籍
pub async fn delete_book(pool: &SqlitePool, id: i32) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM books WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    if result.rows_affected() > 0 {
        crate::db::search::refresh_book_fts(pool, id).await?;
    }
    Ok(result.rows_affected() > 0)
}

/// 刪除書籍並同步清理章節與所有關聯資料（交易）。
///
/// 刪除順序：crawl_tasks → crawl_logs → crawl_books → chapters →
/// book_tags → curated_items → book_shelves → books。
pub async fn delete_book_cascade(
    pool: &SqlitePool,
    id: i32,
) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;

    // 此書的爬取配置 ID（crawl_logs 以此關聯）
    let crawl_book_ids: Vec<i32> =
        sqlx::query_scalar("SELECT id FROM crawl_books WHERE book_id = ?1")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;

    // 爬蟲任務以 book_id 關聯
    sqlx::query("DELETE FROM crawl_tasks WHERE book_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    for crawl_book_id in &crawl_book_ids {
        sqlx::query("DELETE FROM crawl_logs WHERE crawl_book_id = ?1")
            .bind(crawl_book_id)
            .execute(&mut *tx)
            .await?;
    }

    sqlx::query("DELETE FROM crawl_books WHERE book_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM chapters WHERE book_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM book_tags WHERE book_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM curated_items WHERE book_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM book_shelves WHERE book_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    let result = sqlx::query("DELETE FROM books WHERE id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    crate::db::search::refresh_book_fts(pool, id).await?;
    Ok(result.rows_affected() > 0)
}

/// 依書籍 ID 取得章節列表
pub async fn list_chapters_by_book(
    pool: &SqlitePool,
    book_id: i32,
) -> Result<Vec<Chapter>, sqlx::Error> {
    sqlx::query_as::<_, Chapter>("SELECT * FROM chapters WHERE book_id = ?1 ORDER BY chapter_num")
        .bind(book_id)
        .fetch_all(pool)
        .await
}

/// 依書籍 ID 取得前台可見章節列表（排除隱藏章節）
pub async fn list_visible_chapters_by_book(
    pool: &SqlitePool,
    book_id: i32,
) -> Result<Vec<Chapter>, sqlx::Error> {
    sqlx::query_as::<_, Chapter>(
        "SELECT * FROM chapters WHERE book_id = ?1 AND is_hidden = 0 ORDER BY chapter_num",
    )
    .bind(book_id)
    .fetch_all(pool)
    .await
}

/// 取得書籍已使用的卷名列表（依首次出現的章節號排序，含空字串「未分卷」）
pub async fn list_volumes_by_book(
    pool: &SqlitePool,
    book_id: i32,
) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>(
        "SELECT DISTINCT volume_name FROM chapters WHERE book_id = ?1
         ORDER BY MIN(chapter_num)",
    )
    .bind(book_id)
    .fetch_all(pool)
    .await
}

/// 指定書籍是否已有同名卷。
pub async fn volume_exists(
    pool: &SqlitePool,
    book_id: i32,
    volume_name: &str,
) -> Result<bool, sqlx::Error> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM chapters WHERE book_id = ?1 AND volume_name = ?2",
    )
    .bind(book_id)
    .bind(volume_name)
    .fetch_one(pool)
    .await?;
    Ok(count > 0)
}

/// 將指定書籍的整卷重新命名（更新該卷所有章節的 volume_name）。
pub async fn rename_volume(
    pool: &SqlitePool,
    book_id: i32,
    old_name: &str,
    new_name: &str,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE chapters SET volume_name = ?1 WHERE book_id = ?2 AND volume_name = ?3",
    )
    .bind(new_name)
    .bind(book_id)
    .bind(old_name)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// 依書籍 ID 與章節號查詢章節
pub async fn get_chapter_by_num(
    pool: &SqlitePool,
    book_id: i32,
    chapter_num: i32,
) -> Result<Option<Chapter>, sqlx::Error> {
    sqlx::query_as::<_, Chapter>("SELECT * FROM chapters WHERE book_id = ?1 AND chapter_num = ?2")
        .bind(book_id)
        .bind(chapter_num)
        .fetch_optional(pool)
        .await
}

/// 新增章節（volume_name 空字串 = 未分卷），自動依內部 id 產生 public_id。
/// 預設為顯示；爬蟲新建章節請使用 `create_chapter_with_visibility`。
pub async fn create_chapter(
    pool: &SqlitePool,
    book_id: i32,
    chapter_num: i32,
    chapter_title: &str,
    content_offset: i64,
    content_length: i64,
    word_count: i64,
    volume_name: &str,
) -> Result<Chapter, sqlx::Error> {
    create_chapter_with_visibility_and_stats(
        pool,
        book_id,
        chapter_num,
        chapter_title,
        content_offset,
        content_length,
        word_count,
        volume_name,
        false,
        AdultContentStats::default(),
    )
    .await
}

/// 新增章節並指定是否隱藏（`is_hidden = true` 時前台不顯示）。
pub async fn create_chapter_with_visibility(
    pool: &SqlitePool,
    book_id: i32,
    chapter_num: i32,
    chapter_title: &str,
    content_offset: i64,
    content_length: i64,
    word_count: i64,
    volume_name: &str,
    is_hidden: bool,
) -> Result<Chapter, sqlx::Error> {
    create_chapter_with_visibility_and_stats(
        pool,
        book_id,
        chapter_num,
        chapter_title,
        content_offset,
        content_length,
        word_count,
        volume_name,
        is_hidden,
        AdultContentStats::default(),
    )
    .await
}

/// 新增章節並寫入成人內容統計（給手動新增／批量匯入／爬蟲使用）。
pub async fn create_chapter_with_visibility_and_stats(
    pool: &SqlitePool,
    book_id: i32,
    chapter_num: i32,
    chapter_title: &str,
    content_offset: i64,
    content_length: i64,
    word_count: i64,
    volume_name: &str,
    is_hidden: bool,
    stats: AdultContentStats,
) -> Result<Chapter, sqlx::Error> {
    let row = sqlx::query_as::<_, Chapter>(
        "INSERT INTO chapters
            (book_id, chapter_num, chapter_title, content_offset, content_length, word_count,
             volume_name, is_hidden, adult_ratio, effective_char_count, adult_effective_char_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) RETURNING *",
    )
    .bind(book_id)
    .bind(chapter_num)
    .bind(chapter_title)
    .bind(content_offset)
    .bind(content_length)
    .bind(word_count)
    .bind(volume_name)
    .bind(is_hidden as i32)
    .bind(stats.adult_ratio)
    .bind(stats.effective_char_count)
    .bind(stats.adult_effective_char_count)
    .fetch_one(pool)
    .await?;

    // 依剛插入的 id 產生 public_id 並回寫（自動避開既有 public_id）
    let public_id = allocate_public_id(pool, "chapters", row.id).await?;
    sqlx::query("UPDATE chapters SET public_id = ?1 WHERE id = ?2")
        .bind(public_id)
        .bind(row.id)
        .execute(pool)
        .await?;

    let chapter = get_chapter_by_id(pool, row.id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)?;

    // 章節新增後，重新計算所屬書籍字數
    recalc_book_word_count(pool, chapter.book_id).await?;
    // 有實際正文的新章節才視為內容更新（爬蟲先建立空白章節時不更新書籍時間）
    if content_length > 0 {
        touch_book_updated_at(pool, chapter.book_id).await?;
    }

    Ok(chapter)
}

/// 刪除章節（依書籍 ID 與章節號）。僅移除 SQLite 索引記錄，
/// .dat 儲存內採追加寫入，不物理抹除已寫內容（與書籍刪除行為一致）。
pub async fn delete_chapter(
    pool: &SqlitePool,
    book_id: i32,
    chapter_num: i32,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM chapters WHERE book_id = ?1 AND chapter_num = ?2")
        .bind(book_id)
        .bind(chapter_num)
        .execute(pool)
        .await?;

    let deleted = result.rows_affected() > 0;
    if deleted {
        // 章節刪除後，重新計算所屬書籍字數
        recalc_book_word_count(pool, book_id).await?;
    }

    Ok(deleted)
}

/// 批量設定章節隱藏狀態（`ids` 為 chapters.id）。
pub async fn set_chapters_hidden(
    pool: &SqlitePool,
    ids: &[i32],
    is_hidden: bool,
) -> Result<u64, sqlx::Error> {
    if ids.is_empty() {
        return Ok(0);
    }

    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("UPDATE chapters SET is_hidden = ");
    qb.push_bind(is_hidden as i32);
    qb.push(" WHERE id IN (");
    {
        let mut separated = qb.separated(", ");
        for id in ids {
            separated.push_bind(*id);
        }
        separated.push_unseparated(")");
    }

    let result = qb.build().execute(pool).await?;
    Ok(result.rows_affected())
}

/// 批量硬刪除章節（`ids` 為 chapters.id），並重算受影響書籍字數。
/// 與既有單章刪除一致：只移除 SQLite 索引，不物理抹除 `.dat` 內容。
pub async fn delete_chapters_by_ids(
    pool: &SqlitePool,
    ids: &[i32],
) -> Result<u64, sqlx::Error> {
    if ids.is_empty() {
        return Ok(0);
    }

    let mut tx = pool.begin().await?;

    let mut book_qb =
        sqlx::QueryBuilder::<Sqlite>::new("SELECT DISTINCT book_id FROM chapters WHERE id IN (");
    {
        let mut separated = book_qb.separated(", ");
        for id in ids {
            separated.push_bind(*id);
        }
        separated.push_unseparated(")");
    }
    let book_ids: Vec<i32> = book_qb
        .build_query_scalar::<i32>()
        .fetch_all(&mut *tx)
        .await?;

    let mut delete_qb = sqlx::QueryBuilder::<Sqlite>::new("DELETE FROM chapters WHERE id IN (");
    {
        let mut separated = delete_qb.separated(", ");
        for id in ids {
            separated.push_bind(*id);
        }
        separated.push_unseparated(")");
    }
    let result = delete_qb.build().execute(&mut *tx).await?;

    for book_id in book_ids {
        let (total, adult_effective, effective): (i64, i64, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(word_count), 0),
                    COALESCE(SUM(adult_effective_char_count), 0),
                    COALESCE(SUM(effective_char_count), 0)
             FROM chapters WHERE book_id = ?1",
        )
        .bind(book_id)
        .fetch_one(&mut *tx)
        .await?;

        let adult_ratio_avg = if effective > 0 {
            (((adult_effective as f64 / effective as f64) * 100.0).round() as i64)
                .clamp(0, 100)
        } else {
            0
        };

        sqlx::query("UPDATE books SET word_count = ?1, adult_ratio_avg = ?2 WHERE id = ?3")
            .bind(total)
            .bind(adult_ratio_avg)
            .bind(book_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(result.rows_affected())
}

/// 批量遷移章節卷名（`ids` 為 chapters.id），並重算受影響書籍字數與成人內容加權平均。
pub async fn update_chapters_volume_by_ids(
    pool: &SqlitePool,
    ids: &[i32],
    volume_name: &str,
) -> Result<u64, sqlx::Error> {
    if ids.is_empty() {
        return Ok(0);
    }

    let mut tx = pool.begin().await?;

    let mut book_qb =
        sqlx::QueryBuilder::<Sqlite>::new("SELECT DISTINCT book_id FROM chapters WHERE id IN (");
    {
        let mut separated = book_qb.separated(", ");
        for id in ids {
            separated.push_bind(*id);
        }
        separated.push_unseparated(")");
    }
    let book_ids: Vec<i32> = book_qb
        .build_query_scalar::<i32>()
        .fetch_all(&mut *tx)
        .await?;

    let placeholders: Vec<String> = ids.iter().map(|_| "?".to_string()).collect();
    let placeholders_str = placeholders.join(", ");
    let sql = format!("UPDATE chapters SET volume_name = ? WHERE id IN ({})", placeholders_str);
    let mut query = sqlx::query(&sql);
    query = query.bind(volume_name);
    for id in ids {
        query = query.bind(*id);
    }
    let result = query.execute(&mut *tx).await?;

    for book_id in book_ids {
        let (total, adult_effective, effective): (i64, i64, i64) = sqlx::query_as(
            "SELECT COALESCE(SUM(word_count), 0),
                    COALESCE(SUM(adult_effective_char_count), 0),
                    COALESCE(SUM(effective_char_count), 0)
             FROM chapters WHERE book_id = ?1",
        )
        .bind(book_id)
        .fetch_one(&mut *tx)
        .await?;

        let adult_ratio_avg = if effective > 0 {
            (((adult_effective as f64 / effective as f64) * 100.0).round() as i64)
                .clamp(0, 100)
        } else {
            0
        };

        sqlx::query("UPDATE books SET word_count = ?1, adult_ratio_avg = ?2 WHERE id = ?3")
            .bind(total)
            .bind(adult_ratio_avg)
            .bind(book_id)
            .execute(&mut *tx)
            .await?;
    }

    tx.commit().await?;
    Ok(result.rows_affected())
}

/// 更新章節資訊（章節標題、內容偏移量、長度、字數、卷名；統計值不變）
pub async fn update_chapter(
    pool: &SqlitePool,
    id: i32,
    chapter_num: i32,
    chapter_title: Option<&str>,
    content_offset: Option<i64>,
    content_length: Option<i64>,
    word_count: Option<i64>,
    volume_name: Option<&str>,
    is_hidden: Option<bool>,
) -> Result<Chapter, sqlx::Error> {
    update_chapter_with_stats(
        pool,
        id,
        chapter_num,
        chapter_title,
        content_offset,
        content_length,
        word_count,
        volume_name,
        is_hidden,
        None,
    )
    .await
}

/// 更新章節資訊，並可一併更新成人內容統計（`stats = None` 表示保留原值）。
pub async fn update_chapter_with_stats(
    pool: &SqlitePool,
    id: i32,
    chapter_num: i32,
    chapter_title: Option<&str>,
    content_offset: Option<i64>,
    content_length: Option<i64>,
    word_count: Option<i64>,
    volume_name: Option<&str>,
    is_hidden: Option<bool>,
    stats: Option<AdultContentStats>,
) -> Result<Chapter, sqlx::Error> {
    let chapter = get_chapter_by_id(pool, id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)?;

    let chapter_title = chapter_title.unwrap_or(&chapter.chapter_title);
    let content_offset = content_offset.unwrap_or(chapter.content_offset);
    let content_length = content_length.unwrap_or(chapter.content_length);
    let word_count = word_count.unwrap_or(chapter.word_count);
    let volume_name = volume_name.unwrap_or(&chapter.volume_name);
    let is_hidden = is_hidden.unwrap_or(chapter.is_hidden);
    let adult_ratio = stats.map(|s| s.adult_ratio).unwrap_or(chapter.adult_ratio);
    let effective_char_count = stats
        .map(|s| s.effective_char_count)
        .unwrap_or(chapter.effective_char_count);
    let adult_effective_char_count = stats
        .map(|s| s.adult_effective_char_count)
        .unwrap_or(chapter.adult_effective_char_count);

    let row = sqlx::query_as::<_, Chapter>(
        "UPDATE chapters SET chapter_num = ?1, chapter_title = ?2, content_offset = ?3, content_length = ?4,
         word_count = ?5, volume_name = ?6, is_hidden = ?7,
         adult_ratio = ?8, effective_char_count = ?9, adult_effective_char_count = ?10
         WHERE id = ?11 RETURNING *",
    )
    .bind(chapter_num)
    .bind(chapter_title)
    .bind(content_offset)
    .bind(content_length)
    .bind(word_count)
    .bind(volume_name)
    .bind(is_hidden)
    .bind(adult_ratio)
    .bind(effective_char_count)
    .bind(adult_effective_char_count)
    .bind(id)
    .fetch_one(pool)
    .await?;

    // 章節更新後，重新計算所屬書籍字數
    recalc_book_word_count(pool, row.book_id).await?;
    // 章節內容編輯 → 更新書籍「更新時間」
    touch_book_updated_at(pool, row.book_id).await?;

    Ok(row)
}

/// 僅更新章節的成人內容統計（供整書重新統計使用）。
pub async fn update_chapter_adult_stats(
    pool: &SqlitePool,
    id: i32,
    stats: AdultContentStats,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE chapters SET adult_ratio = ?1, effective_char_count = ?2, adult_effective_char_count = ?3
         WHERE id = ?4",
    )
    .bind(stats.adult_ratio)
    .bind(stats.effective_char_count)
    .bind(stats.adult_effective_char_count)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// 依 ID 查詢章節
async fn get_chapter_by_id(pool: &SqlitePool, id: i32) -> Result<Option<Chapter>, sqlx::Error> {
    sqlx::query_as::<_, Chapter>("SELECT * FROM chapters WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// 依用戶名查詢後台管理員
pub async fn get_admin_user_by_username(
    pool: &SqlitePool,
    username: &str,
) -> Result<Option<AdminUser>, sqlx::Error> {
    sqlx::query_as::<_, AdminUser>("SELECT * FROM admin_users WHERE username = ?1")
        .bind(username)
        .fetch_optional(pool)
        .await
}

/// 新增後台管理員
pub async fn create_admin_user(
    pool: &SqlitePool,
    username: &str,
    password_hash: &str,
    email: Option<&str>,
) -> Result<AdminUser, sqlx::Error> {
    let row = sqlx::query_as::<_, AdminUser>(
        "INSERT INTO admin_users (username, password_hash, email) VALUES (?1, ?2, ?3) RETURNING *",
    )
    .bind(username)
    .bind(password_hash)
    .bind(email)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 依 ID 查詢後台管理員
pub async fn get_admin_user_by_id(
    pool: &SqlitePool,
    id: i32,
) -> Result<Option<AdminUser>, sqlx::Error> {
    sqlx::query_as::<_, AdminUser>("SELECT * FROM admin_users WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// 更新後台管理員狀態（`active` / `disabled`）
pub async fn update_admin_user_status(
    pool: &SqlitePool,
    id: i32,
    status: &str,
) -> Result<AdminUser, sqlx::Error> {
    let row = sqlx::query_as::<_, AdminUser>(
        "UPDATE admin_users SET status = ?1, updated_at = datetime('now')
         WHERE id = ?2 RETURNING *",
    )
    .bind(status)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 重置後台管理員密碼
pub async fn reset_admin_user_password(
    pool: &SqlitePool,
    id: i32,
    password_hash: &str,
) -> Result<AdminUser, sqlx::Error> {
    let row = sqlx::query_as::<_, AdminUser>(
        "UPDATE admin_users SET password_hash = ?1, updated_at = datetime('now')
         WHERE id = ?2 RETURNING *",
    )
    .bind(password_hash)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 取得後台管理員數量（用於判斷是否為首次安裝）。
pub async fn count_admin_users(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM admin_users")
        .fetch_one(pool)
        .await
}

/// 取得後台管理員列表（支援分頁）
pub async fn list_admin_users(
    pool: &SqlitePool,
    limit: i32,
    offset: i32,
) -> Result<Vec<AdminUser>, sqlx::Error> {
    sqlx::query_as::<_, AdminUser>(
        "SELECT * FROM admin_users ORDER BY created_at DESC LIMIT ?1 OFFSET ?2",
    )
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
}

/// 依用戶名查詢用戶（前端會員）
pub async fn get_user_by_username(
    pool: &SqlitePool,
    username: &str,
) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as::<_, User>("SELECT * FROM users WHERE username = ?1")
        .bind(username)
        .fetch_optional(pool)
        .await
}

/// 新增用戶
pub async fn create_user(
    pool: &SqlitePool,
    username: &str,
    password_hash: &str,
    email: Option<&str>,
) -> Result<User, sqlx::Error> {
    let row = sqlx::query_as::<_, User>(
        "INSERT INTO users (username, password_hash, email) VALUES (?1, ?2, ?3) RETURNING *",
    )
    .bind(username)
    .bind(password_hash)
    .bind(email)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 依 ID 查詢用戶
pub async fn get_user_by_id(pool: &SqlitePool, id: i32) -> Result<Option<User>, sqlx::Error> {
    sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// 更新用戶狀態（`active` / `disabled`）
pub async fn update_user_status(
    pool: &SqlitePool,
    id: i32,
    status: &str,
) -> Result<User, sqlx::Error> {
    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET status = ?1, updated_at = datetime('now')
         WHERE id = ?2 RETURNING *",
    )
    .bind(status)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 重置用戶密碼（管理員）
pub async fn reset_user_password(
    pool: &SqlitePool,
    id: i32,
    password_hash: &str,
) -> Result<User, sqlx::Error> {
    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET password_hash = ?1, updated_at = datetime('now')
         WHERE id = ?2 RETURNING *",
    )
    .bind(password_hash)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 用戶自我修改密碼（需驗證舊密碼）
pub async fn update_user_password(
    pool: &SqlitePool,
    id: i32,
    old_password: &str,
    new_password_hash: &str,
) -> Result<User, sqlx::Error> {
    // 先驗證舊密碼
    let user = sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| sqlx::Error::RowNotFound)?;

    let password_hash = argon2::password_hash::PasswordHash::new(&user.password_hash)
        .map_err(|_| sqlx::Error::ColumnNotFound("invalid hash".into()))?;
    let is_valid = argon2::Argon2::default()
        .verify_password(old_password.as_bytes(), &password_hash)
        .is_ok();
    if !is_valid {
        return Err(sqlx::Error::ColumnNotFound("old password mismatch".into()));
    }

    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET password_hash = ?1, updated_at = datetime('now')
         WHERE id = ?2 RETURNING *",
    )
    .bind(new_password_hash)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 用戶自我修改基本資料（暱稱、電子郵件；用戶名/登錄名不可更改）
pub async fn update_user_profile(
    pool: &SqlitePool,
    id: i32,
    nickname: &str,
    email: Option<&str>,
    show_adult_covers: Option<bool>,
) -> Result<User, sqlx::Error> {
    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET nickname = ?1, email = ?2,
         show_adult_covers = COALESCE(?3, show_adult_covers),
         updated_at = datetime('now')
         WHERE id = ?4 RETURNING *",
    )
    .bind(nickname)
    .bind(email)
    .bind(show_adult_covers)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 更新會員「全部顯示 18+ 封面」偏好。
pub async fn update_user_adult_preference(
    pool: &SqlitePool,
    id: i32,
    show_adult_covers: bool,
) -> Result<User, sqlx::Error> {
    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET show_adult_covers = ?1, updated_at = datetime('now')
         WHERE id = ?2 RETURNING *",
    )
    .bind(show_adult_covers)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 用戶修改頭像
pub async fn update_user_avatar(
    pool: &SqlitePool,
    id: i32,
    avatar_url: Option<&str>,
) -> Result<User, sqlx::Error> {
    let row = sqlx::query_as::<_, User>(
        "UPDATE users SET avatar_url = ?1, updated_at = datetime('now')
         WHERE id = ?2 RETURNING *",
    )
    .bind(avatar_url)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 取得用戶列表（支援分頁）
pub async fn list_users(
    pool: &SqlitePool,
    limit: i32,
    offset: i32,
) -> Result<Vec<User>, sqlx::Error> {
    sqlx::query_as::<_, User>("SELECT * FROM users ORDER BY created_at DESC LIMIT ?1 OFFSET ?2")
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
}

/// 將書籍加入用戶書架（冪等：重複加入不報錯），並重算該書收藏數。
/// 回傳 `(BookShelf, inserted)`，`inserted` 表示是否為新插入（重複加入則為 `false`）。
pub async fn add_to_bookshelf(
    pool: &SqlitePool,
    user_id: i32,
    book_id: i32,
) -> Result<(BookShelf, bool), sqlx::Error> {
    let result = sqlx::query("INSERT OR IGNORE INTO book_shelves (user_id, book_id) VALUES (?1, ?2)")
        .bind(user_id)
        .bind(book_id)
        .execute(pool)
        .await?;
    let inserted = result.rows_affected() > 0;

    let row = sqlx::query_as::<_, BookShelf>(
        "SELECT * FROM book_shelves WHERE user_id = ?1 AND book_id = ?2",
    )
    .bind(user_id)
    .bind(book_id)
    .fetch_one(pool)
    .await?;

    // 收藏數以 book_shelves 為唯一真實來源，加入後立即重算
    recalc_book_favorite_count(pool, book_id).await?;

    Ok((row, inserted))
}

/// 將書籍移出用戶書架；回傳是否有實際移除，並重算該書收藏數。
pub async fn remove_from_bookshelf(
    pool: &SqlitePool,
    user_id: i32,
    book_id: i32,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM book_shelves WHERE user_id = ?1 AND book_id = ?2")
        .bind(user_id)
        .bind(book_id)
        .execute(pool)
        .await?;

    let removed = result.rows_affected() > 0;
    if removed {
        // 收藏數以 book_shelves 為唯一真實來源，移除後立即重算
        recalc_book_favorite_count(pool, book_id).await?;
    }

    Ok(removed)
}

/// 檢查書架中是否已存在指定書籍（供多維度統計判斷是否應累加收藏）。
pub async fn book_shelf_entry_exists(
    pool: &SqlitePool,
    user_id: i32,
    book_id: i32,
) -> Result<bool, sqlx::Error> {
    let count: Option<i64> = sqlx::query_scalar(
        "SELECT COUNT(*) FROM book_shelves WHERE user_id = ?1 AND book_id = ?2",
    )
    .bind(user_id)
    .bind(book_id)
    .fetch_optional(pool)
    .await?;
    Ok(count.unwrap_or(0) > 0)
}

/// 檢查會員今日是否已推薦過指定書籍（東八區 `day_key`，格式 YYYYMMDD）。
pub async fn has_book_vote_today(
    pool: &SqlitePool,
    user_id: i32,
    book_id: i32,
    day_key: i64,
) -> Result<bool, sqlx::Error> {
    let count: Option<i64> = sqlx::query_scalar(
        "SELECT COUNT(*) FROM book_votes WHERE user_id = ?1 AND book_id = ?2 AND day_key = ?3",
    )
    .bind(user_id)
    .bind(book_id)
    .bind(day_key)
    .fetch_optional(pool)
    .await?;
    Ok(count.unwrap_or(0) > 0)
}

/// 寫入會員今日推薦記錄；回傳是否為新插入（`false` 表示今天已推薦過）。
pub async fn insert_book_vote(
    pool: &SqlitePool,
    user_id: i32,
    book_id: i32,
    day_key: i64,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "INSERT OR IGNORE INTO book_votes (user_id, book_id, day_key) VALUES (?1, ?2, ?3)",
    )
    .bind(user_id)
    .bind(book_id)
    .bind(day_key)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// 重新計算並更新指定書籍的收藏數（`book_shelves` 筆數）。
/// 書籍不存在時回傳 `None`。
pub async fn recalc_book_favorite_count(
    pool: &SqlitePool,
    book_id: i32,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "UPDATE books
         SET favorite_count = (SELECT COUNT(*) FROM book_shelves WHERE book_id = ?1)
         WHERE id = ?1
         RETURNING favorite_count",
    )
    .bind(book_id)
    .fetch_optional(pool)
    .await
}

/// 累加指定書籍的點擊數，回傳最新值（書籍不存在時回傳 `None`）。
pub async fn increment_book_view_count(
    pool: &SqlitePool,
    book_id: i32,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "UPDATE books SET view_count = view_count + 1 WHERE id = ?1 RETURNING view_count",
    )
    .bind(book_id)
    .fetch_optional(pool)
    .await
}

/// 累加指定書籍的推薦數，回傳最新值（書籍不存在時回傳 `None`）。
pub async fn increment_book_recommend_count(
    pool: &SqlitePool,
    book_id: i32,
) -> Result<Option<i64>, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "UPDATE books SET recommend_count = recommend_count + 1 WHERE id = ?1 RETURNING recommend_count",
    )
    .bind(book_id)
    .fetch_optional(pool)
    .await
}

/// 查詢用戶書架中的書籍
pub async fn list_bookshelf(
    pool: &SqlitePool,
    user_id: i32,
) -> Result<Vec<BookShelf>, sqlx::Error> {
    sqlx::query_as::<_, BookShelf>("SELECT * FROM book_shelves WHERE user_id = ?1 ORDER BY id")
        .bind(user_id)
        .fetch_all(pool)
        .await
}

/// 查詢用戶書架中的書籍詳情（含書籍資訊，供管理後台會員管理使用）
pub async fn list_bookshelf_with_books(
    pool: &SqlitePool,
    user_id: i32,
) -> Result<Vec<(BookShelf, Book)>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT bs.id AS bs_id, bs.user_id AS bs_user_id, bs.book_id AS bs_book_id, bs.created_at AS bs_created_at, \
                b.id AS b_id, b.title AS b_title, b.author AS b_author, b.cover AS b_cover, \
                b.description AS b_description, b.status AS b_status, b.is_hidden AS b_is_hidden, b.is_adult AS b_is_adult, b.is_classic AS b_is_classic, b.adult_ratio_avg AS b_adult_ratio_avg, \
                b.word_count AS b_word_count, b.favorite_count AS b_favorite_count, b.view_count AS b_view_count, b.recommend_count AS b_recommend_count, \
                b.created_at AS b_created_at, b.updated_at AS b_updated_at \
         FROM book_shelves bs \
         JOIN books b ON b.id = bs.book_id \
         WHERE bs.user_id = ?1 \
         ORDER BY bs.id"
    )
    .bind(user_id)
    .fetch_all(pool)
    .await?;

    let mut result: Vec<(BookShelf, Book)> = Vec::new();
    for row in rows {
        let bookshelf = BookShelf {
            id: row.try_get("bs_id")?,
            user_id: row.try_get("bs_user_id")?,
            book_id: row.try_get("bs_book_id")?,
            created_at: row.try_get("bs_created_at")?,
        };
        let book = Book {
            id: row.try_get("b_id")?,
            public_id: None,
            title: row.try_get("b_title")?,
            author: row.try_get("b_author")?,
            cover: row.try_get("b_cover")?,
            description: row.try_get("b_description")?,
            status: row.try_get("b_status")?,
            is_hidden: row.try_get("b_is_hidden")?,
            is_adult: row.try_get("b_is_adult")?,
            is_classic: row.try_get("b_is_classic")?,
            word_count: row.try_get("b_word_count")?,
            adult_ratio_avg: row.try_get("b_adult_ratio_avg")?,
            favorite_count: row.try_get("b_favorite_count")?,
            view_count: row.try_get("b_view_count")?,
            recommend_count: row.try_get("b_recommend_count")?,
            created_at: row.try_get("b_created_at")?,
            updated_at: row.try_get("b_updated_at")?,
        };
        result.push((bookshelf, book));
    }
    Ok(result)
}

/// 查詢用戶書架中的書籍詳情（分頁，供管理後台會員書架頁使用）
pub async fn list_bookshelf_with_books_paginated(
    pool: &SqlitePool,
    user_id: i32,
    limit: i32,
    offset: i32,
) -> Result<(Vec<(BookShelf, Book)>, i64), sqlx::Error> {
    // 先查詢總數
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM book_shelves WHERE user_id = ?1")
        .bind(user_id)
        .fetch_one(pool)
        .await?;

    // 再查詢分頁數據
    let rows = sqlx::query(
        "SELECT bs.id AS bs_id, bs.user_id AS bs_user_id, bs.book_id AS bs_book_id, bs.created_at AS bs_created_at, \
                b.id AS b_id, b.title AS b_title, b.author AS b_author, b.cover AS b_cover, \
                b.description AS b_description, b.status AS b_status, b.is_hidden AS b_is_hidden, b.is_adult AS b_is_adult, b.is_classic AS b_is_classic, b.adult_ratio_avg AS b_adult_ratio_avg, \
                b.word_count AS b_word_count, b.favorite_count AS b_favorite_count, b.view_count AS b_view_count, b.recommend_count AS b_recommend_count, \
                b.created_at AS b_created_at, b.updated_at AS b_updated_at \
         FROM book_shelves bs \
         JOIN books b ON b.id = bs.book_id \
         WHERE bs.user_id = ?1 \
         ORDER BY bs.id \
         LIMIT ?2 OFFSET ?3"
    )
    .bind(user_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let mut result: Vec<(BookShelf, Book)> = Vec::new();
    for row in rows {
        let bookshelf = BookShelf {
            id: row.try_get("bs_id")?,
            user_id: row.try_get("bs_user_id")?,
            book_id: row.try_get("bs_book_id")?,
            created_at: row.try_get("bs_created_at")?,
        };
        let book = Book {
            id: row.try_get("b_id")?,
            public_id: None,
            title: row.try_get("b_title")?,
            author: row.try_get("b_author")?,
            cover: row.try_get("b_cover")?,
            description: row.try_get("b_description")?,
            status: row.try_get("b_status")?,
            is_hidden: row.try_get("b_is_hidden")?,
            is_adult: row.try_get("b_is_adult")?,
            is_classic: row.try_get("b_is_classic")?,
            word_count: row.try_get("b_word_count")?,
            adult_ratio_avg: row.try_get("b_adult_ratio_avg")?,
            favorite_count: row.try_get("b_favorite_count")?,
            view_count: row.try_get("b_view_count")?,
            recommend_count: row.try_get("b_recommend_count")?,
            created_at: row.try_get("b_created_at")?,
            updated_at: row.try_get("b_updated_at")?,
        };
        result.push((bookshelf, book));
    }
    Ok((result, total))
}

// ---------------------------------------------------------------------------
// 標籤管理 + 書籍標籤關聯
// ---------------------------------------------------------------------------

/// 取得全部標籤（依分組排序順序、分組名稱、標籤排序順序、標籤 ID 排序）
pub async fn list_tags(pool: &SqlitePool, enabled_only: bool) -> Result<Vec<Tag>, sqlx::Error> {
    if enabled_only {
        sqlx::query_as::<_, Tag>(
            "SELECT * FROM tags WHERE is_enabled = 1 ORDER BY group_sort_order, group_name, sort_order, id",
        )
        .fetch_all(pool)
        .await
    } else {
        sqlx::query_as::<_, Tag>(
            "SELECT * FROM tags ORDER BY group_sort_order, group_name, sort_order, id",
        )
        .fetch_all(pool)
        .await
    }
}

/// 更新單個標籤的排序順序
pub async fn update_tag_sort(
    pool: &SqlitePool,
    id: i32,
    sort_order: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE tags SET sort_order = ?1 WHERE id = ?2")
        .bind(sort_order)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

/// 批次更新標籤排序順序
pub async fn update_tags_sort(pool: &SqlitePool, tags: &[(i32, i32)]) -> Result<(), sqlx::Error> {
    for (id, sort_order) in tags {
        update_tag_sort(pool, *id, *sort_order).await?;
    }
    Ok(())
}

/// 更新標籤精選狀態
pub async fn update_tag_featured(
    pool: &SqlitePool,
    id: i32,
    is_featured: bool,
) -> Result<Tag, sqlx::Error> {
    let row =
        sqlx::query_as::<_, Tag>("UPDATE tags SET is_featured = ?1 WHERE id = ?2 RETURNING *")
            .bind(is_featured as i32)
            .bind(id)
            .fetch_one(pool)
            .await?;
    Ok(row)
}

/// 更新標籤啟用/禁用狀態
pub async fn update_tag_enabled(
    pool: &SqlitePool,
    id: i32,
    is_enabled: bool,
) -> Result<Tag, sqlx::Error> {
    let row = sqlx::query_as::<_, Tag>("UPDATE tags SET is_enabled = ?1 WHERE id = ?2 RETURNING *")
        .bind(is_enabled as i32)
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(row)
}

/// 取得精選標籤列表（is_featured = 1），回傳 id + name
pub async fn list_featured_tags(pool: &SqlitePool) -> Result<Vec<(i32, String)>, sqlx::Error> {
    let rows =
        sqlx::query("SELECT id, name FROM tags WHERE is_featured = 1 ORDER BY sort_order, id")
            .fetch_all(pool)
            .await?;
    let mut result = Vec::new();
    for row in rows {
        let id: i32 = row.get("id");
        let name: String = row.get("name");
        result.push((id, name));
    }
    Ok(result)
}

/// 取得全部已啟用標籤列表（is_enabled = 1），回傳 id + name + group_name
pub async fn list_enabled_tags(
    pool: &SqlitePool,
) -> Result<Vec<(i32, String, String)>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, name, group_name FROM tags WHERE is_enabled = 1 ORDER BY group_sort_order, group_name, sort_order, id",
    )
    .fetch_all(pool)
    .await?;
    let mut result = Vec::new();
    for row in rows {
        let id: i32 = row.get("id");
        let name: String = row.get("name");
        let group_name: String = row.get("group_name");
        result.push((id, name, group_name));
    }
    Ok(result)
}

/// 更新標籤分組排序（批次更新同分組的所有標籤）
pub async fn update_tag_group_sort(
    pool: &SqlitePool,
    group_name: &str,
    sort_order: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE tags SET group_sort_order = ?1 WHERE group_name = ?2")
        .bind(sort_order)
        .bind(group_name)
        .execute(pool)
        .await?;
    Ok(())
}

/// 批次更新多個分組的排序順序
pub async fn update_tag_groups_sort(
    pool: &SqlitePool,
    groups: &[(String, i32)],
) -> Result<(), sqlx::Error> {
    for (group_name, sort_order) in groups {
        update_tag_group_sort(pool, group_name, *sort_order).await?;
    }
    Ok(())
}

/// 新增標籤
pub async fn create_tag(
    pool: &SqlitePool,
    name: &str,
    group_name: &str,
) -> Result<Tag, sqlx::Error> {
    // 如果是新分組（該分組尚無標籤），取全域最大 + 1
    let group_exists: bool =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM tags WHERE group_name = ?1")
            .bind(group_name)
            .fetch_one(pool)
            .await
            .unwrap_or(0)
            > 0;

    let sort_order = if group_exists {
        // 已存在的分組，使用該分組的 sort_order
        sqlx::query_scalar::<_, i32>(
            "SELECT group_sort_order FROM tags WHERE group_name = ?1 LIMIT 1",
        )
        .bind(group_name)
        .fetch_one(pool)
        .await
        .unwrap_or(0)
    } else {
        // 新分組，取全域最大 + 1
        sqlx::query_scalar::<_, i32>("SELECT COALESCE(MAX(group_sort_order), 0) + 1 FROM tags")
            .fetch_one(pool)
            .await
            .unwrap_or(1)
    };

    // 新標籤排序：取同分組現有最大 sort_order + 1
    let tag_sort: i32 = sqlx::query_scalar::<_, i32>(
        "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM tags WHERE group_name = ?1",
    )
    .bind(group_name)
    .fetch_one(pool)
    .await
    .unwrap_or(1);

    let row = sqlx::query_as::<_, Tag>(
        "INSERT INTO tags (name, group_name, group_sort_order, sort_order, is_featured, is_enabled) VALUES (?1, ?2, ?3, ?4, 0, 1) RETURNING *",
    )
    .bind(name)
    .bind(group_name)
    .bind(sort_order)
    .bind(tag_sort)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 更新標籤（名稱、分組）
pub async fn update_tag(
    pool: &SqlitePool,
    id: i32,
    name: Option<&str>,
    group_name: Option<&str>,
) -> Result<Tag, sqlx::Error> {
    // 如果分組變更，繼承新分組的 sort_order（若新分組已有標籤）
    let new_sort = if let Some(gn) = group_name {
        sqlx::query_scalar::<_, i32>(
            "SELECT group_sort_order FROM tags WHERE group_name = ?1 LIMIT 1",
        )
        .bind(gn)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
    } else {
        None
    };

    let row = sqlx::query_as::<_, Tag>(
        "UPDATE tags SET name = COALESCE(?1, name),
         group_name = COALESCE(?2, group_name),
         group_sort_order = COALESCE(?3, group_sort_order)
         WHERE id = ?4 RETURNING *",
    )
    .bind(name)
    .bind(group_name)
    .bind(new_sort)
    .bind(id)
    .fetch_one(pool)
    .await?;
    crate::db::search::refresh_fts_for_tag(pool, row.id).await?;
    Ok(row)
}

/// 刪除標籤（連帶刪除關聯）
pub async fn delete_tag(pool: &SqlitePool, id: i32) -> Result<bool, sqlx::Error> {
    let book_ids: Vec<i32> = sqlx::query_scalar("SELECT book_id FROM book_tags WHERE tag_id = ?1")
        .bind(id)
        .fetch_all(pool)
        .await?;

    let result = sqlx::query("DELETE FROM tags WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;

    if result.rows_affected() > 0 {
        // 明確清理關聯（不依賴 PRAGMA foreign_keys），並更新受影響書籍的搜尋索引
        sqlx::query("DELETE FROM book_tags WHERE tag_id = ?1")
            .bind(id)
            .execute(pool)
            .await?;
        for book_id in book_ids {
            crate::db::search::refresh_book_fts(pool, book_id).await?;
        }
    }
    Ok(result.rows_affected() > 0)
}

/// 取得書籍的標籤列表（依分組、名稱排序）
pub async fn list_book_tags(pool: &SqlitePool, book_id: i32) -> Result<Vec<Tag>, sqlx::Error> {
    sqlx::query_as::<_, Tag>(
        "SELECT t.* FROM tags t JOIN book_tags bt ON t.id = bt.tag_id
         WHERE bt.book_id = ?1 ORDER BY t.group_sort_order, t.group_name, t.sort_order, t.id",
    )
    .bind(book_id)
    .fetch_all(pool)
    .await
}

/// 全量取代書籍標籤集合（先清後插，交易內完成）
pub async fn set_book_tags(
    pool: &SqlitePool,
    book_id: i32,
    tag_ids: &[i32],
) -> Result<Vec<Tag>, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM book_tags WHERE book_id = ?1")
        .bind(book_id)
        .execute(&mut *tx)
        .await?;
    for tag_id in tag_ids {
        sqlx::query("INSERT OR IGNORE INTO book_tags (book_id, tag_id) VALUES (?1, ?2)")
            .bind(book_id)
            .bind(tag_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    crate::db::search::refresh_book_fts(pool, book_id).await?;
    list_book_tags(pool, book_id).await
}

// ---------------------------------------------------------------------------
// 精選榜單（強力推薦 / 新書精選 / 經典完結）
// ---------------------------------------------------------------------------

/// 精選榜單條目（含書籍資訊，依 sort_order 排序）
#[derive(Clone, Debug, serde::Serialize, sqlx::FromRow)]
pub struct CuratedItem {
    pub id: i32,
    pub list_type: String,
    pub book_id: i32,
    pub sort_order: i64,
    pub created_at: String,
    pub title: String,
    pub author: String,
    pub cover: Option<String>,
}

fn valid_list_type(list_type: &str) -> bool {
    matches!(list_type, "strongly" | "new" | "classic")
}

/// 取得榜單條目（依序）
pub async fn list_curated(
    pool: &SqlitePool,
    list_type: &str,
) -> Result<Vec<CuratedItem>, sqlx::Error> {
    sqlx::query_as::<_, CuratedItem>(
        "SELECT c.id, c.list_type, c.book_id, c.sort_order, c.created_at,
                b.title, b.author, b.cover
         FROM curated_items c JOIN books b ON b.id = c.book_id
         WHERE c.list_type = ?1 ORDER BY c.sort_order, c.id",
    )
    .bind(list_type)
    .fetch_all(pool)
    .await
}

/// 首頁新書精選（依 curated_items list_type='new' 排序，join 書籍完整欄位）
pub async fn list_new_books(pool: &SqlitePool) -> Result<Vec<Book>, sqlx::Error> {
    sqlx::query_as::<_, Book>(
        "SELECT b.id, b.public_id, b.title, b.author, b.cover, b.description, b.status,
                b.is_hidden, b.is_adult, b.is_classic, b.word_count, b.adult_ratio_avg, b.favorite_count, b.view_count, b.recommend_count,
                b.created_at, b.updated_at
         FROM curated_items c JOIN books b ON b.id = c.book_id
         WHERE c.list_type = 'new' AND b.is_hidden = 0
         ORDER BY c.sort_order, c.id",
    )
    .fetch_all(pool)
    .await
}

/// 加入榜單（排序置於末位）
pub async fn add_curated(
    pool: &SqlitePool,
    list_type: &str,
    book_id: i32,
) -> Result<CuratedItem, sqlx::Error> {
    if !valid_list_type(list_type) {
        return Err(sqlx::Error::RowNotFound);
    }
    let max_order: Option<i64> =
        sqlx::query_scalar("SELECT MAX(sort_order) FROM curated_items WHERE list_type = ?1")
            .bind(list_type)
            .fetch_one(pool)
            .await?;
    let order = max_order.map(|m| m + 1).unwrap_or(0);
    let row = sqlx::query_as::<_, CuratedItem>(
        "INSERT INTO curated_items (list_type, book_id, sort_order)
         VALUES (?1, ?2, ?3)
         RETURNING id, list_type, book_id, sort_order, created_at,
                   (SELECT title FROM books WHERE id = ?2) AS title,
                   (SELECT author FROM books WHERE id = ?2) AS author,
                   (SELECT cover FROM books WHERE id = ?2) AS cover",
    )
    .bind(list_type)
    .bind(book_id)
    .bind(order)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 移除榜單條目
pub async fn remove_curated(pool: &SqlitePool, id: i32) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM curated_items WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// 依 book_ids 陣列順序重排（交易內全量更新 sort_order）
pub async fn reorder_curated(
    pool: &SqlitePool,
    list_type: &str,
    book_ids: &[i32],
) -> Result<(), sqlx::Error> {
    if !valid_list_type(list_type) {
        return Err(sqlx::Error::RowNotFound);
    }
    let mut tx = pool.begin().await?;
    for (i, book_id) in book_ids.iter().enumerate() {
        sqlx::query(
            "UPDATE curated_items SET sort_order = ?1
             WHERE list_type = ?2 AND book_id = ?3",
        )
        .bind(i as i64)
        .bind(list_type)
        .bind(book_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// D-01：統計計數（供儀表板 /api/stats 使用）
// ---------------------------------------------------------------------------

/// 書籍總數
pub async fn count_books(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM books")
        .fetch_one(pool)
        .await
}

/// 章節總數
pub async fn count_chapters(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM chapters")
        .fetch_one(pool)
        .await
}

/// 用戶總數
pub async fn count_users(pool: &SqlitePool) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
        .fetch_one(pool)
        .await
}

// ---------------------------------------------------------------------------
// G-02：站點設置鍵值讀寫
// ---------------------------------------------------------------------------

/// 取得單一設置值（不存在回 None）
pub async fn get_setting(pool: &SqlitePool, key: &str) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar::<_, String>("SELECT value FROM settings WHERE key = ?1")
        .bind(key)
        .fetch_optional(pool)
        .await
}

/// 取得全部設置（依 key 排序，回 `(key, value)` 列表）
pub async fn list_settings(pool: &SqlitePool) -> Result<Vec<(String, String)>, sqlx::Error> {
    sqlx::query_as::<_, (String, String)>("SELECT key, value FROM settings ORDER BY key")
        .fetch_all(pool)
        .await
}

/// 設定值（upsert：存在則更新，不存在則新增），回傳寫入後的值
pub async fn set_setting(pool: &SqlitePool, key: &str, value: &str) -> Result<String, sqlx::Error> {
    sqlx::query(
        "INSERT INTO settings (key, value, updated_at)
         VALUES (?1, ?2, datetime('now'))
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = datetime('now')",
    )
    .bind(key)
    .bind(value)
    .execute(pool)
    .await?;
    Ok(value.to_string())
}

// ---------------------------------------------------------------------------
// Banner（首頁輪播圖）repository
// ---------------------------------------------------------------------------

/// 查詢所有啟用的輪播圖（依 sort_order 升序，供前端首頁使用）
pub async fn list_banners_enabled(pool: &SqlitePool) -> Result<Vec<Banner>, sqlx::Error> {
    sqlx::query_as::<_, Banner>(
        "SELECT * FROM banners WHERE is_enabled = 1 ORDER BY sort_order ASC, id ASC",
    )
    .fetch_all(pool)
    .await
}

/// 查詢全部輪播圖（依 sort_order 升序，供管理後台使用）
pub async fn list_banners_admin(pool: &SqlitePool) -> Result<Vec<Banner>, sqlx::Error> {
    sqlx::query_as::<_, Banner>("SELECT * FROM banners ORDER BY sort_order ASC, id ASC")
        .fetch_all(pool)
        .await
}

/// 新增輪播圖
pub async fn create_banner(
    pool: &SqlitePool,
    image_url: &str,
    title: Option<&str>,
    link_url: Option<&str>,
    sort_order: i32,
) -> Result<Banner, sqlx::Error> {
    let row = sqlx::query_as::<_, Banner>(
        "INSERT INTO banners (image_url, title, link_url, sort_order, is_enabled, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 1, datetime('now'), datetime('now'))
         RETURNING *",
    )
    .bind(image_url)
    .bind(title)
    .bind(link_url)
    .bind(sort_order)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 更新輪播圖排序
pub async fn update_banner_sort(
    pool: &SqlitePool,
    id: i32,
    sort_order: i32,
) -> Result<Banner, sqlx::Error> {
    let row = sqlx::query_as::<_, Banner>(
        "UPDATE banners SET sort_order = ?1, updated_at = datetime('now')
         WHERE id = ?2 RETURNING *",
    )
    .bind(sort_order)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 更新輪播圖啟用/禁用狀態
pub async fn update_banner_status(
    pool: &SqlitePool,
    id: i32,
    is_enabled: bool,
) -> Result<Banner, sqlx::Error> {
    let enabled_val: i32 = if is_enabled { 1 } else { 0 };
    let row = sqlx::query_as::<_, Banner>(
        "UPDATE banners SET is_enabled = ?1, updated_at = datetime('now')
         WHERE id = ?2 RETURNING *",
    )
    .bind(enabled_val)
    .bind(id)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 更新輪播圖標題、連結網址與排序（管理後台編輯用）
pub async fn update_banner(
    pool: &SqlitePool,
    id: i32,
    title: Option<&str>,
    link_url: Option<&str>,
    sort_order: Option<i32>,
) -> Result<Banner, sqlx::Error> {
    // 動態建構 SET 子句，只更新提供的欄位
    let mut updates: Vec<String> = Vec::new();
    updates.push("updated_at = datetime('now')".to_string());

    let mut query = sqlx::QueryBuilder::<Sqlite>::new("UPDATE banners SET ");
    query.push("updated_at = datetime('now')");

    if let Some(t) = title {
        query.push(", title = ");
        query.push_bind(t.to_string());
    }
    if let Some(l) = link_url {
        query.push(", link_url = ");
        query.push_bind(l.to_string());
    }
    if let Some(s) = sort_order {
        query.push(", sort_order = ");
        query.push_bind(s);
    }

    query.push(" WHERE id = ");
    query.push_bind(id);
    query.push(" RETURNING *");

    let row = query.build_query_as::<Banner>().fetch_one(pool).await?;
    Ok(row)
}

/// 刪除輪播圖
pub async fn delete_banner(pool: &SqlitePool, id: i32) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM banners WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// 爬蟲管理：來源網站 (crawl_sources)
// ---------------------------------------------------------------------------

/// 建立來源網站
pub async fn create_crawl_source(
    pool: &SqlitePool,
    req: &crate::db::models::CreateCrawlSourceRequest,
) -> Result<crate::db::models::CrawlSource, sqlx::Error> {
    let row = sqlx::query_as::<_, crate::db::models::CrawlSource>(
        r#"INSERT INTO crawl_sources (name, base_url, content_selector, title_selector, list_selector, chapter_url_pattern, headers, is_enabled, use_sidecar, referer_mode)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
           RETURNING *"#,
    )
    .bind(&req.name)
    .bind(&req.base_url)
    .bind(&req.content_selector)
    .bind(&req.title_selector)
    .bind(&req.list_selector)
    .bind(&req.chapter_url_pattern)
    .bind(&req.headers)
    .bind(req.is_enabled.unwrap_or(true) as i32)
    .bind(req.use_sidecar.unwrap_or(false) as i32)
    .bind(req.referer_mode.as_deref().unwrap_or("list"))
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 列出來源網站
pub async fn list_crawl_sources(
    pool: &SqlitePool,
    enabled_only: Option<bool>,
) -> Result<Vec<crate::db::models::CrawlSource>, sqlx::Error> {
    let query = match enabled_only {
        Some(true) => "SELECT * FROM crawl_sources WHERE is_enabled = 1 ORDER BY id",
        _ => "SELECT * FROM crawl_sources ORDER BY id",
    };
    sqlx::query_as::<_, crate::db::models::CrawlSource>(query)
        .fetch_all(pool)
        .await
}

/// 依 ID 查詢來源網站
pub async fn get_crawl_source_by_id(
    pool: &SqlitePool,
    id: i32,
) -> Result<Option<crate::db::models::CrawlSource>, sqlx::Error> {
    sqlx::query_as::<_, crate::db::models::CrawlSource>("SELECT * FROM crawl_sources WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// 更新來源網站（僅更新提供的欄位）
pub async fn update_crawl_source(
    pool: &SqlitePool,
    id: i32,
    req: &crate::db::models::UpdateCrawlSourceRequest,
) -> Result<crate::db::models::CrawlSource, sqlx::Error> {
    let mut query =
        sqlx::QueryBuilder::<Sqlite>::new("UPDATE crawl_sources SET updated_at = datetime('now')");
    if let Some(name) = &req.name {
        query.push(", name = ");
        query.push_bind(name);
    }
    if let Some(base_url) = &req.base_url {
        query.push(", base_url = ");
        query.push_bind(base_url);
    }
    if let Some(content_selector) = &req.content_selector {
        query.push(", content_selector = ");
        query.push_bind(content_selector);
    }
    if let Some(title_selector) = &req.title_selector {
        query.push(", title_selector = ");
        query.push_bind(title_selector);
    }
    if let Some(list_selector) = &req.list_selector {
        query.push(", list_selector = ");
        query.push_bind(list_selector);
    }
    if let Some(chapter_url_pattern) = &req.chapter_url_pattern {
        query.push(", chapter_url_pattern = ");
        query.push_bind(chapter_url_pattern);
    }
    if let Some(headers) = &req.headers {
        query.push(", headers = ");
        query.push_bind(headers);
    }
    if let Some(is_enabled) = req.is_enabled {
        query.push(", is_enabled = ");
        query.push_bind(is_enabled as i32);
    }
    if let Some(use_sidecar) = req.use_sidecar {
        query.push(", use_sidecar = ");
        query.push_bind(use_sidecar as i32);
    }
    if let Some(referer_mode) = &req.referer_mode {
        query.push(", referer_mode = ");
        query.push_bind(referer_mode);
    }
    query.push(" WHERE id = ");
    query.push_bind(id);
    query.push(" RETURNING *");

    let row = query
        .build_query_as::<crate::db::models::CrawlSource>()
        .fetch_one(pool)
        .await?;
    Ok(row)
}

/// 刪除來源網站
pub async fn delete_crawl_source(pool: &SqlitePool, id: i32) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM crawl_sources WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// 爬蟲管理：書籍爬取配置 (crawl_books)
// ---------------------------------------------------------------------------

/// 建立書籍爬取配置
pub async fn create_crawl_book(
    pool: &SqlitePool,
    req: &crate::db::models::CreateCrawlBookRequest,
) -> Result<crate::db::models::CrawlBook, sqlx::Error> {
    let row = sqlx::query_as::<_, crate::db::models::CrawlBook>(
        r#"INSERT INTO crawl_books (book_id, source_id, source_book_id, source_book_url, start_chapter_title, end_chapter_title, is_enabled, crawl_interval, clean_enabled, clean_regex, convert_enabled, last_crawled_chapter_num, crawl_count)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, 0, 0)
           RETURNING *"#,
    )
    .bind(req.book_id)
    .bind(req.source_id)
    .bind(&req.source_book_id)
    .bind(&req.source_book_url)
    .bind(&req.start_chapter_title)
    .bind(&req.end_chapter_title)
    .bind(req.is_enabled.unwrap_or(true) as i32)
    .bind(&req.crawl_interval)
    .bind(req.clean_enabled.unwrap_or(true) as i32)
    .bind(&req.clean_regex)
    .bind(req.convert_enabled.unwrap_or(true) as i32)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

/// 列出書籍爬取配置
pub async fn list_crawl_books(
    pool: &SqlitePool,
    enabled_only: Option<bool>,
) -> Result<Vec<crate::db::models::CrawlBook>, sqlx::Error> {
    let query = match enabled_only {
        Some(true) => "SELECT * FROM crawl_books WHERE is_enabled = 1 ORDER BY id",
        _ => "SELECT * FROM crawl_books ORDER BY id",
    };
    sqlx::query_as::<_, crate::db::models::CrawlBook>(query)
        .fetch_all(pool)
        .await
}

/// 依 ID 查詢書籍爬取配置
pub async fn get_crawl_book_by_id(
    pool: &SqlitePool,
    id: i32,
) -> Result<Option<crate::db::models::CrawlBook>, sqlx::Error> {
    sqlx::query_as::<_, crate::db::models::CrawlBook>("SELECT * FROM crawl_books WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// 查詢帶書籍與來源詳情的爬取配置摘要
pub async fn get_crawl_book_with_details(
    pool: &SqlitePool,
    id: i32,
) -> Result<Option<crate::db::models::CrawlStatus>, sqlx::Error> {
    let row = sqlx::query_as::<_, crate::db::models::CrawlStatus>(
        r#"SELECT cb.id as crawl_book_id, cb.book_id, b.title as book_title,
                  cb.source_id, cs.name as source_name, cb.source_book_id,
                  cb.source_book_url, cb.start_chapter_title, cb.end_chapter_title,
                  cb.is_enabled, cb.last_crawled_chapter_num,
                  cb.last_crawled_at, cb.crawl_count
           FROM crawl_books cb
           JOIN books b ON cb.book_id = b.id
           JOIN crawl_sources cs ON cb.source_id = cs.id
           WHERE cb.id = ?1"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// 列出帶書籍與來源詳情的爬取配置摘要（供後台列表使用）。
///
/// 使用 LEFT JOIN 並以 COALESCE 補預設名稱，避免書籍或來源被刪除後整筆配置
/// 從列表中消失（否則使用者無法在後台看到並刪除它）。
pub async fn list_crawl_status(
    pool: &SqlitePool,
    enabled_only: Option<bool>,
) -> Result<Vec<crate::db::models::CrawlStatus>, sqlx::Error> {
    let query = match enabled_only {
        Some(true) => {
            r#"SELECT cb.id as crawl_book_id, cb.book_id,
                      COALESCE(b.title, '（書籍已刪除）') as book_title,
                      cb.source_id, COALESCE(cs.name, '（來源已刪除）') as source_name,
                      cb.source_book_id, cb.source_book_url,
                      cb.start_chapter_title, cb.end_chapter_title,
                      cb.is_enabled, cb.last_crawled_chapter_num,
                      cb.last_crawled_at, cb.crawl_count,
                      cb.next_crawl_at, cb.crawl_interval,
                      cb.clean_enabled, cb.clean_regex, cb.convert_enabled
               FROM crawl_books cb
               LEFT JOIN books b ON cb.book_id = b.id
               LEFT JOIN crawl_sources cs ON cb.source_id = cs.id
               WHERE cb.is_enabled = 1
               ORDER BY cb.id"#
        }
        _ => {
            r#"SELECT cb.id as crawl_book_id, cb.book_id,
                      COALESCE(b.title, '（書籍已刪除）') as book_title,
                      cb.source_id, COALESCE(cs.name, '（來源已刪除）') as source_name,
                      cb.source_book_id, cb.source_book_url,
                      cb.start_chapter_title, cb.end_chapter_title,
                      cb.is_enabled, cb.last_crawled_chapter_num,
                      cb.last_crawled_at, cb.crawl_count,
                      cb.next_crawl_at, cb.crawl_interval,
                      cb.clean_enabled, cb.clean_regex, cb.convert_enabled
               FROM crawl_books cb
               LEFT JOIN books b ON cb.book_id = b.id
               LEFT JOIN crawl_sources cs ON cb.source_id = cs.id
               ORDER BY cb.id"#
        }
    };
    sqlx::query_as::<_, crate::db::models::CrawlStatus>(query)
        .fetch_all(pool)
        .await
}

/// 更新書籍爬取配置（僅更新提供的欄位）
pub async fn update_crawl_book(
    pool: &SqlitePool,
    id: i32,
    req: &crate::db::models::UpdateCrawlBookRequest,
) -> Result<crate::db::models::CrawlBook, sqlx::Error> {
    let mut query =
        sqlx::QueryBuilder::<Sqlite>::new("UPDATE crawl_books SET updated_at = datetime('now')");
    if let Some(book_id) = req.book_id {
        query.push(", book_id = ");
        query.push_bind(book_id);
    }
    if let Some(source_id) = req.source_id {
        query.push(", source_id = ");
        query.push_bind(source_id);
    }
    if let Some(source_book_id) = &req.source_book_id {
        query.push(", source_book_id = ");
        query.push_bind(source_book_id);
    }
    if let Some(source_book_url) = &req.source_book_url {
        query.push(", source_book_url = ");
        query.push_bind(source_book_url);
    }
    if let Some(start_chapter_title) = &req.start_chapter_title {
        query.push(", start_chapter_title = ");
        query.push_bind(start_chapter_title);
    }
    if let Some(end_chapter_title) = &req.end_chapter_title {
        query.push(", end_chapter_title = ");
        query.push_bind(end_chapter_title);
    }
    if let Some(is_enabled) = req.is_enabled {
        query.push(", is_enabled = ");
        query.push_bind(is_enabled as i32);
    }
    if let Some(crawl_interval) = &req.crawl_interval {
        query.push(", crawl_interval = ");
        query.push_bind(crawl_interval);
    }
    if let Some(clean_enabled) = req.clean_enabled {
        query.push(", clean_enabled = ");
        query.push_bind(clean_enabled as i32);
    }
    if let Some(clean_regex) = &req.clean_regex {
        query.push(", clean_regex = ");
        query.push_bind(clean_regex);
    }
    if let Some(convert_enabled) = req.convert_enabled {
        query.push(", convert_enabled = ");
        query.push_bind(convert_enabled as i32);
    }
    query.push(" WHERE id = ");
    query.push_bind(id);
    query.push(" RETURNING *");

    let row = query
        .build_query_as::<crate::db::models::CrawlBook>()
        .fetch_one(pool)
        .await?;
    Ok(row)
}

/// 刪除書籍爬取配置
pub async fn delete_crawl_book(pool: &SqlitePool, id: i32) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM crawl_books WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// 列出到期需自動爬取的書籍配置（is_enabled=1 且有 crawl_interval 且 next_crawl_at 已到或為空）
pub async fn list_due_crawl_books(
    pool: &SqlitePool,
) -> Result<Vec<crate::db::models::CrawlBook>, sqlx::Error> {
    sqlx::query_as::<_, crate::db::models::CrawlBook>(
        r#"SELECT * FROM crawl_books
           WHERE is_enabled = 1
             AND crawl_interval IS NOT NULL
             AND crawl_interval != ''
             AND (
               next_crawl_at IS NULL
               OR datetime(REPLACE(SUBSTR(next_crawl_at, 1, 19), 'T', ' ')) <= datetime('now')
             )
           ORDER BY id"#,
    )
    .fetch_all(pool)
    .await
}

/// 更新書籍爬取配置的下次爬取時間
pub async fn update_crawl_book_next_crawl_at(
    pool: &SqlitePool,
    id: i32,
    next_crawl_at: Option<String>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE crawl_books SET next_crawl_at = ?1, updated_at = datetime('now') WHERE id = ?2",
    )
    .bind(next_crawl_at)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// 更新爬取進度（最後爬取章節號、時間、計數、章節 URL）
pub async fn update_crawl_progress(
    pool: &SqlitePool,
    crawl_book_id: i32,
    chapter_num: i32,
    chapter_url: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"UPDATE crawl_books
           SET last_crawled_chapter_num = ?1,
               last_crawled_at = datetime('now'),
               crawl_count = crawl_count + 1,
               last_crawled_chapter_url = COALESCE(?2, last_crawled_chapter_url),
               updated_at = datetime('now')
           WHERE id = ?3"#,
    )
    .bind(chapter_num)
    .bind(chapter_url)
    .bind(crawl_book_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// 僅更新「最後爬取章節號 / 章節 URL」（章節號取較大者，不回退）。
///
/// 供兩階段爬取的章節任務使用：任務順序未必等於章節順序，
/// 因此不可直接覆寫 `last_crawled_chapter_num`。
pub async fn update_crawl_book_last_chapter(
    pool: &SqlitePool,
    crawl_book_id: i32,
    chapter_num: i32,
    chapter_url: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"UPDATE crawl_books
           SET last_crawled_chapter_num = MAX(last_crawled_chapter_num, ?1),
               last_crawled_at = datetime('now'),
               last_crawled_chapter_url = COALESCE(?2, last_crawled_chapter_url),
               updated_at = datetime('now')
           WHERE id = ?3"#,
    )
    .bind(chapter_num)
    .bind(chapter_url)
    .bind(crawl_book_id)
    .execute(pool)
    .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// 爬蟲管理：爬取記錄 (crawl_logs)
// ---------------------------------------------------------------------------

/// 建立爬取記錄
pub async fn create_crawl_log(
    pool: &SqlitePool,
    crawl_book_id: i32,
    chapter_num: i32,
    chapter_title: Option<&str>,
    status: &str,
    error_message: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"INSERT INTO crawl_logs (crawl_book_id, chapter_num, chapter_title, status, error_message)
           VALUES (?1, ?2, ?3, ?4, ?5)"#,
    )
    .bind(crawl_book_id)
    .bind(chapter_num)
    .bind(chapter_title)
    .bind(status)
    .bind(error_message)
    .execute(pool)
    .await?;
    Ok(())
}

/// 列出指定書籍的爬取記錄（分頁，依時間倒序）
pub async fn list_crawl_logs(
    pool: &SqlitePool,
    crawl_book_id: i32,
    limit: i32,
    offset: i32,
) -> Result<Vec<crate::db::models::CrawlLog>, sqlx::Error> {
    sqlx::query_as::<_, crate::db::models::CrawlLog>(
        "SELECT * FROM crawl_logs WHERE crawl_book_id = ?1 ORDER BY crawled_at DESC LIMIT ?2 OFFSET ?3",
    )
    .bind(crawl_book_id)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await
}

/// 列出爬取記錄（可依配置與狀態篩選、分頁，含所屬書籍標題）
pub async fn list_crawl_logs_filtered(
    pool: &SqlitePool,
    crawl_book_id: Option<i32>,
    status: Option<&str>,
    limit: i32,
    offset: i32,
) -> Result<Vec<crate::db::models::CrawlLogDetail>, sqlx::Error> {
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new(
        r#"SELECT cl.id, cl.crawl_book_id, COALESCE(cb.book_id, 0) as book_id,
                  COALESCE(b.title, '（書籍已刪除）') as book_title,
                  cl.chapter_num, cl.chapter_title, cl.status, cl.error_message, cl.crawled_at
           FROM crawl_logs cl
           LEFT JOIN crawl_books cb ON cl.crawl_book_id = cb.id
           LEFT JOIN books b ON cb.book_id = b.id"#,
    );
    let mut where_added = false;
    if let Some(cid) = crawl_book_id {
        qb.push(" WHERE cl.crawl_book_id = ").push_bind(cid);
        where_added = true;
    }
    if let Some(s) = status {
        qb.push(if where_added {
            " AND cl.status = "
        } else {
            " WHERE cl.status = "
        });
        qb.push_bind(s.to_string());
    }
    qb.push(" ORDER BY cl.crawled_at DESC, cl.id DESC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);
    qb.build_query_as::<crate::db::models::CrawlLogDetail>()
        .fetch_all(pool)
        .await
}

/// 計算爬取記錄筆數（可依配置與狀態篩選）
pub async fn count_crawl_logs_filtered(
    pool: &SqlitePool,
    crawl_book_id: Option<i32>,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM crawl_logs cl");
    let mut where_added = false;
    if let Some(cid) = crawl_book_id {
        qb.push(" WHERE cl.crawl_book_id = ").push_bind(cid);
        where_added = true;
    }
    if let Some(s) = status {
        qb.push(if where_added {
            " AND cl.status = "
        } else {
            " WHERE cl.status = "
        });
        qb.push_bind(s.to_string());
    }
    let row: (i64,) = qb.build_query_as::<(i64,)>().fetch_one(pool).await?;
    Ok(row.0)
}

/// 清除爬取記錄；`crawl_book_id` 為 None 時清除全部
pub async fn delete_crawl_logs(
    pool: &SqlitePool,
    crawl_book_id: Option<i32>,
) -> Result<u64, sqlx::Error> {
    let result = match crawl_book_id {
        Some(cid) => {
            sqlx::query("DELETE FROM crawl_logs WHERE crawl_book_id = ?1")
                .bind(cid)
                .execute(pool)
                .await?
        }
        None => sqlx::query("DELETE FROM crawl_logs").execute(pool).await?,
    };
    Ok(result.rows_affected())
}

// ---------------------------------------------------------------------------
// 爬蟲任務狀態 (crawl_tasks)
// ---------------------------------------------------------------------------

/// 建立排隊中的爬蟲任務，回傳任務 id。
pub async fn create_crawl_task(
    pool: &SqlitePool,
    task: &crate::crawler::CrawlTask,
) -> Result<i32, sqlx::Error> {
    let result = sqlx::query(
        r#"INSERT INTO crawl_tasks
           (book_id, chapter_index, target_url, content_selector, crawl_book_id, use_sidecar, status, task_type)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'queued', ?7)"#,
    )
    .bind(task.book_id as i64)
    .bind(task.chapter_index as i32)
    .bind(&task.target_url)
    .bind(&task.content_selector)
    .bind(task.crawl_book_id)
    .bind(task.use_sidecar)
    .bind(&task.task_type)
    .execute(pool)
    .await?;

    Ok(result.last_insert_rowid() as i32)
}

/// 將任務標記為執行中。
pub async fn mark_crawl_task_running(pool: &SqlitePool, id: i32) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE crawl_tasks SET status = 'running', started_at = datetime('now') WHERE id = ?1 AND status = 'queued'",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// 將任務標記為完成或失敗。
pub async fn mark_crawl_task_finished(
    pool: &SqlitePool,
    id: i32,
    status: &str,
    via_sidecar: bool,
    error_message: Option<&str>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE crawl_tasks SET status = ?1, via_sidecar = ?2, error_message = ?3, finished_at = datetime('now') WHERE id = ?4",
    )
    .bind(status)
    .bind(via_sidecar)
    .bind(error_message)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(())
}

/// 將失敗任務重設為 queued，清除錯誤與時間戳（供重試）。
pub async fn reset_crawl_task_for_retry(
    pool: &SqlitePool,
    id: i32,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE crawl_tasks SET status = 'queued', error_message = NULL, started_at = NULL, finished_at = NULL
         WHERE id = ?1 AND status = 'failed'",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// 列出爬蟲任務（可依狀態篩選、分頁，新到舊）。
pub async fn list_crawl_tasks(
    pool: &SqlitePool,
    status: Option<&str>,
    limit: i32,
    offset: i32,
) -> Result<Vec<crate::db::models::CrawlTaskRecord>, sqlx::Error> {
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("SELECT * FROM crawl_tasks");
    if let Some(status) = status {
        qb.push(" WHERE status = ").push_bind(status.to_string());
    }
    qb.push(" ORDER BY id DESC LIMIT ")
        .push_bind(limit)
        .push(" OFFSET ")
        .push_bind(offset);

    qb.build_query_as::<crate::db::models::CrawlTaskRecord>()
        .fetch_all(pool)
        .await
}

/// 計算爬蟲任務筆數。
pub async fn count_crawl_tasks(
    pool: &SqlitePool,
    status: Option<&str>,
) -> Result<i64, sqlx::Error> {
    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("SELECT COUNT(*) FROM crawl_tasks");
    if let Some(status) = status {
        qb.push(" WHERE status = ").push_bind(status.to_string());
    }
    let row: (i64,) = qb.build_query_as::<(i64,)>().fetch_one(pool).await?;
    Ok(row.0)
}

/// 指定爬取配置是否仍有排隊中／執行中的任務。
pub async fn has_pending_crawl_tasks_for_book(
    pool: &SqlitePool,
    crawl_book_id: i32,
) -> Result<bool, sqlx::Error> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM crawl_tasks WHERE crawl_book_id = ?1 AND status IN ('queued', 'running')",
    )
    .bind(crawl_book_id)
    .fetch_one(pool)
    .await?;
    Ok(count > 0)
}

/// 取得單一爬蟲任務。
pub async fn get_crawl_task(
    pool: &SqlitePool,
    id: i32,
) -> Result<Option<crate::db::models::CrawlTaskRecord>, sqlx::Error> {
    sqlx::query_as::<_, crate::db::models::CrawlTaskRecord>(
        "SELECT * FROM crawl_tasks WHERE id = ?1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// 清除已結束的爬蟲任務（success / failed），保留 queued / running。
pub async fn delete_finished_crawl_tasks(pool: &SqlitePool) -> Result<u64, sqlx::Error> {
    let result = sqlx::query("DELETE FROM crawl_tasks WHERE status IN ('success', 'failed')")
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

/// 啟動時將上次執行遺留的 queued/running 任務標記為失敗。
pub async fn fail_stale_crawl_tasks(pool: &SqlitePool) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE crawl_tasks SET status = 'failed', error_message = '服務重啟，任務中斷', finished_at = datetime('now') WHERE status IN ('queued', 'running')",
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

// ---------------------------------------------------------------------------
// 訊息管理（後台）
// ---------------------------------------------------------------------------

/// 後台訊息列表項目（含收件者資訊）。
#[derive(Debug, Clone, sqlx::FromRow, serde::Serialize)]
pub struct AdminMessageRow {
    pub id: i32,
    pub user_id: Option<i32>,
    pub username: Option<String>,
    pub msg_type: String,
    pub title: String,
    pub content: String,
    pub is_read: bool,
    pub created_at: String,
}

/// 後台訊息列表（群發 + 指定會員），支援關鍵字／類型／群發篩選。
pub async fn list_messages_admin(
    pool: &SqlitePool,
    keyword: &str,
    msg_type: Option<&str>,
    broadcast: Option<bool>,
    limit: i32,
    offset: i32,
) -> Result<(Vec<AdminMessageRow>, i64), sqlx::Error> {
    let limit = limit.clamp(1, 100);
    let offset = offset.max(0);
    let like = format!("%{}%", keyword.trim());
    let has_keyword = i32::from(!keyword.trim().is_empty());
    let type_filter = msg_type.unwrap_or("");
    let broadcast_filter = broadcast
        .map(|b| if b { "1" } else { "0" })
        .unwrap_or("");

    let rows = sqlx::query_as::<_, AdminMessageRow>(
        "SELECT m.id, m.user_id, u.username, m.type AS msg_type, m.title, m.content, \
                m.is_read, m.created_at \
         FROM messages m LEFT JOIN users u ON u.id = m.user_id \
         WHERE (?1 = 0 OR m.title LIKE ?2 OR m.content LIKE ?2) \
           AND (?3 = '' OR m.type = ?3) \
           AND (?4 = '' OR CASE WHEN m.user_id IS NULL THEN '1' ELSE '0' END = ?4) \
         ORDER BY m.created_at DESC, m.id DESC LIMIT ?5 OFFSET ?6",
    )
    .bind(has_keyword)
    .bind(&like)
    .bind(type_filter)
    .bind(broadcast_filter)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let total = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM messages m \
         WHERE (?1 = 0 OR m.title LIKE ?2 OR m.content LIKE ?2) \
           AND (?3 = '' OR m.type = ?3) \
           AND (?4 = '' OR CASE WHEN m.user_id IS NULL THEN '1' ELSE '0' END = ?4)",
    )
    .bind(has_keyword)
    .bind(&like)
    .bind(type_filter)
    .bind(broadcast_filter)
    .fetch_one(pool)
    .await?;

    Ok((rows, total))
}

/// 建立訊息：`recipients` 內 `None` = 群發（只建一列），`Some(id)` = 指定會員。
pub async fn create_messages(
    pool: &SqlitePool,
    recipients: &[Option<i32>],
    msg_type: &str,
    title: &str,
    content: &str,
) -> Result<usize, sqlx::Error> {
    let mut tx = pool.begin().await?;
    for recipient in recipients {
        sqlx::query(
            "INSERT INTO messages (user_id, type, title, content) VALUES (?1, ?2, ?3, ?4)",
        )
        .bind(recipient)
        .bind(msg_type)
        .bind(title)
        .bind(content)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(recipients.len())
}

/// 後台刪除訊息（群發或指定會員），並清除群發的會員狀態。
pub async fn delete_message_admin(pool: &SqlitePool, id: i32) -> Result<bool, sqlx::Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM message_user_states WHERE message_id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let result = sqlx::query("DELETE FROM messages WHERE id = ?1")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(result.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// 錯誤回報
// ---------------------------------------------------------------------------

/// 章節錯誤回報列表項目。
#[derive(Debug, Clone, sqlx::FromRow, serde::Serialize)]
pub struct ErrorReportRow {
    pub id: i32,
    pub book_id: i32,
    pub chapter_id: Option<i32>,
    pub book_public_id: Option<i64>,
    pub chapter_public_id: Option<i64>,
    pub book_title: String,
    pub chapter_title: String,
    pub chapter_num: Option<i32>,
    pub reason: String,
    pub status: String,
    pub user_id: Option<i32>,
    pub created_at: String,
}

#[allow(clippy::too_many_arguments)]
pub async fn create_error_report(
    pool: &SqlitePool,
    book_id: i32,
    chapter_id: Option<i32>,
    book_public_id: Option<i64>,
    chapter_public_id: Option<i64>,
    book_title: &str,
    chapter_title: &str,
    chapter_num: Option<i32>,
    reason: &str,
    user_id: Option<i32>,
    ip: Option<&str>,
) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar(
        "INSERT INTO error_reports \
           (book_id, chapter_id, book_public_id, chapter_public_id, book_title, chapter_title, \
            chapter_num, reason, user_id, ip) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) RETURNING id",
    )
    .bind(book_id)
    .bind(chapter_id)
    .bind(book_public_id)
    .bind(chapter_public_id)
    .bind(book_title)
    .bind(chapter_title)
    .bind(chapter_num)
    .bind(reason)
    .bind(user_id)
    .bind(ip)
    .fetch_one(pool)
    .await
}

pub async fn get_error_report(
    pool: &SqlitePool,
    id: i32,
) -> Result<Option<ErrorReportRow>, sqlx::Error> {
    sqlx::query_as::<_, ErrorReportRow>("SELECT * FROM error_reports WHERE id = ?1")
        .bind(id)
        .fetch_optional(pool)
        .await
}

/// 會員今日（東八區）錯誤回報次數。
pub async fn count_member_error_reports_today(
    pool: &SqlitePool,
    user_id: i32,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM error_reports \
         WHERE user_id = ?1 AND date(created_at, '+8 hours') = date('now', '+8 hours')",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
}

/// 訪客今日（東八區）同 IP 錯誤回報次數。
pub async fn count_guest_error_reports_today(
    pool: &SqlitePool,
    ip: &str,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM error_reports \
         WHERE user_id IS NULL AND ip = ?1 \
           AND date(created_at, '+8 hours') = date('now', '+8 hours')",
    )
    .bind(ip)
    .fetch_one(pool)
    .await
}

/// 會員今日（東八區）推薦投稿次數。
pub async fn count_recommendations_today(
    pool: &SqlitePool,
    user_id: i32,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM book_recommendations \
         WHERE user_id = ?1 AND date(created_at, '+8 hours') = date('now', '+8 hours')",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
}

pub async fn list_error_reports(
    pool: &SqlitePool,
    status: Option<&str>,
    limit: i32,
    offset: i32,
) -> Result<(Vec<ErrorReportRow>, i64), sqlx::Error> {
    let limit = limit.clamp(1, 100);
    let offset = offset.max(0);
    let status_filter = status.unwrap_or("");

    let rows = sqlx::query_as::<_, ErrorReportRow>(
        "SELECT * FROM error_reports \
         WHERE (?1 = '' OR status = ?1) \
         ORDER BY created_at DESC, id DESC LIMIT ?2 OFFSET ?3",
    )
    .bind(status_filter)
    .bind(limit)
    .bind(offset)
    .fetch_all(pool)
    .await?;

    let total = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM error_reports WHERE (?1 = '' OR status = ?1)",
    )
    .bind(status_filter)
    .fetch_one(pool)
    .await?;

    Ok((rows, total))
}

pub async fn update_error_report_status(
    pool: &SqlitePool,
    id: i32,
    status: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE error_reports SET status = ?1, updated_at = datetime('now') WHERE id = ?2",
    )
    .bind(status)
    .bind(id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn delete_error_report(pool: &SqlitePool, id: i32) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM error_reports WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

// ---------------------------------------------------------------------------
// 推薦投稿管理
// ---------------------------------------------------------------------------

pub async fn update_recommendation_status(
    pool: &SqlitePool,
    id: i32,
    status: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("UPDATE book_recommendations SET status = ?1 WHERE id = ?2")
        .bind(status)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn delete_recommendation(pool: &SqlitePool, id: i32) -> Result<bool, sqlx::Error> {
    let result = sqlx::query("DELETE FROM book_recommendations WHERE id = ?1")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}
