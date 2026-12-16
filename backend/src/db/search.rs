//! 書籍全文檢索索引（SQLite FTS5）
//!
//! - 僅索引「書名、作者、作品簡介、標籤」。
//! - 中文以空白切分為單字 token，查詢時以片語（phrase）比對，
//!   避免 unicode61 對 CJK 不分詞導致子字串搜不到。
//! - 查詢字串先經 OpenCC 正規化為臺灣正體（簡體輸入也能命中繁體資料）。

use std::sync::OnceLock;

use sqlx::sqlite::SqlitePool;
use sqlx::FromRow;

use crate::crawler::locale::TwLocalizer;

fn localizer() -> &'static TwLocalizer {
    static LOCALIZER: OnceLock<TwLocalizer> = OnceLock::new();
    LOCALIZER.get_or_init(|| TwLocalizer::new().expect("failed to initialize OpenCC for search"))
}

/// 簡體／偽繁體 → 臺灣正體。
pub fn to_traditional(text: &str) -> String {
    localizer().convert_to_tw(text)
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x3400..=0x4DBF   // CJK Ext A
        | 0x4E00..=0x9FFF // CJK Unified
        | 0xF900..=0xFAFF // CJK Compatibility
        | 0x20000..=0x2FA1F // CJK Ext B–F
    )
}

/// 在每個 CJK 字元前後插入空白，讓 FTS5 單字成 token。
pub fn normalize_for_fts(text: &str) -> String {
    let mut spaced = String::with_capacity(text.len() * 2);
    for ch in text.chars() {
        if is_cjk(ch) {
            spaced.push(' ');
            spaced.push(ch);
            spaced.push(' ');
        } else {
            spaced.push(ch);
        }
    }
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 組出 FTS5 `MATCH` 查詢字串。
///
/// 使用者以空白分隔多個關鍵字時，各關鍵字之間為 AND；每個關鍵字本身
/// 以片語比對（連續字元）。無法組出有效查詢時回傳空字串。
pub fn build_match_query(keyword: &str) -> String {
    let traditional = to_traditional(keyword.trim());
    let mut phrases: Vec<String> = Vec::new();
    for chunk in traditional.split_whitespace() {
        let normalized = normalize_for_fts(chunk);
        if normalized.is_empty() {
            continue;
        }
        phrases.push(format!("\"{}\"", normalized.replace('"', "\"\"")));
    }
    phrases.join(" AND ")
}

#[derive(Debug, FromRow)]
struct FtsSourceRow {
    id: i32,
    title: String,
    author: String,
    description: String,
    tags: String,
}

const SOURCE_SELECT: &str = r#"
SELECT b.id,
       b.title,
       b.author,
       COALESCE(b.description, '') AS description,
       COALESCE(GROUP_CONCAT(t.name, ' '), '') AS tags
FROM books b
LEFT JOIN book_tags bt ON bt.book_id = b.id
LEFT JOIN tags t ON t.id = bt.tag_id
"#;

fn prepare(row: FtsSourceRow) -> (i32, String, String, String, String) {
    (
        row.id,
        normalize_for_fts(&to_traditional(&row.title)),
        normalize_for_fts(&to_traditional(&row.author)),
        normalize_for_fts(&to_traditional(&row.description)),
        normalize_for_fts(&to_traditional(&row.tags)),
    )
}

/// 重建全部索引（啟動時執行，確保索引與資料一致）。
pub async fn rebuild_books_fts(pool: &SqlitePool) -> Result<(), sqlx::Error> {
    let sql = format!("{SOURCE_SELECT} GROUP BY b.id");
    let rows = sqlx::query_as::<_, FtsSourceRow>(&sql)
        .fetch_all(pool)
        .await?;

    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM books_fts").execute(&mut *tx).await?;
    for row in rows {
        let (id, title, author, description, tags) = prepare(row);
        sqlx::query(
            "INSERT INTO books_fts (book_id, title, author, description, tags) VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(id)
        .bind(title)
        .bind(author)
        .bind(description)
        .bind(tags)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// 更新單本書的索引（書籍新增、修改、刪除後呼叫）。
pub async fn refresh_book_fts(pool: &SqlitePool, book_id: i32) -> Result<(), sqlx::Error> {
    let sql = format!("{SOURCE_SELECT} WHERE b.id = ?1 GROUP BY b.id");
    let row = sqlx::query_as::<_, FtsSourceRow>(&sql)
        .bind(book_id)
        .fetch_optional(pool)
        .await?;

    sqlx::query("DELETE FROM books_fts WHERE book_id = ?1")
        .bind(book_id)
        .execute(pool)
        .await?;

    if let Some(row) = row {
        let (id, title, author, description, tags) = prepare(row);
        sqlx::query(
            "INSERT INTO books_fts (book_id, title, author, description, tags) VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(id)
        .bind(title)
        .bind(author)
        .bind(description)
        .bind(tags)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// 標籤名稱異動後，更新所有使用該標籤的書籍索引。
pub async fn refresh_fts_for_tag(pool: &SqlitePool, tag_id: i32) -> Result<(), sqlx::Error> {
    let book_ids: Vec<i32> =
        sqlx::query_scalar("SELECT book_id FROM book_tags WHERE tag_id = ?1")
            .bind(tag_id)
            .fetch_all(pool)
            .await?;
    for book_id in book_ids {
        refresh_book_fts(pool, book_id).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simplified_chinese_is_converted_to_traditional() {
        assert_eq!(to_traditional("这个软件"), "這個軟體");
    }

    #[test]
    fn cjk_is_split_into_single_char_tokens() {
        assert_eq!(normalize_for_fts("都市"), "都 市");
        assert_eq!(normalize_for_fts("都市abc"), "都 市 abc");
        assert_eq!(normalize_for_fts("Harry"), "Harry");
    }

    #[test]
    fn match_query_combines_phrases_with_and() {
        assert_eq!(
            build_match_query("都市 愛情"),
            "\"都 市\" AND \"愛 情\""
        );
        // 簡體輸入正規化後應能命中繁體索引
        assert_eq!(build_match_query("这个"), "\"這 個\"");
    }
}
