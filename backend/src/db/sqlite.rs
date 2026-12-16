//! SQLite 連線初始化
//!
//! 對應藍圖文檔：
//! - 結構化數據：SQLite (WAL 模式) 存儲書目、章節索引、用戶數據。
//! - PRAGMA 優化：journal_mode = WAL, synchronous = NORMAL, cache_size = -64000, temp_store = MEMORY。
//! - 資料庫遷移：在連線池建立後自動執行 `./migrations` 目錄下的 SQL 腳本。

use sqlx::sqlite::{SqliteConnectOptions, SqlitePool, SqlitePoolOptions};
use std::path::Path;

// 嵌入式遷移腳本，編譯時驗證 SQL 語法
static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// 初始化 SQLite 連線池，開啟 `data/novel.db` 並套用高效能 PRAGMA 設定。
pub async fn init_sqlite(db_path: &str) -> Result<SqlitePool, sqlx::Error> {
    // 確保資料目錄存在
    if let Some(parent) = Path::new(db_path).parent() {
        std::fs::create_dir_all(parent)?;
    }

    // 建立連線池（A-06：檔案不存在時自動建立，支援空 data 目錄首次啟動）
    // 單連線：多連線池下 `INSERT ... RETURNING` 的寫入在 statement 釋放前，
    // 另一連線可能讀到舊快照（寫入後立即讀取的競態）；
    // 本應用為單程序嵌入式 SQLite，串行化可保證 read-your-writes。
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await?;

    // 套用 PRAGMA 優化（與藍圖文檔一致）
    sqlx::query("PRAGMA journal_mode = WAL").execute(&pool).await?;
    sqlx::query("PRAGMA synchronous = NORMAL").execute(&pool).await?;
    sqlx::query("PRAGMA cache_size = -64000").execute(&pool).await?;
    sqlx::query("PRAGMA temp_store = MEMORY").execute(&pool).await?;

    // 執行資料庫遷移
    MIGRATOR.run(&pool).await?;

    // 回填既有書籍/章節的 public_id（遷移後舊記錄為 NULL）
    crate::db::repository::ensure_public_ids(&pool).await?;

    // 回填既有書籍的字數統計（所有章節 word_count 總和）
    crate::db::repository::recalc_all_books_word_count(&pool).await?;

    // 重建書籍全文檢索索引（FTS5，內容含繁簡正規化與 CJK 分詞）
    crate::db::search::rebuild_books_fts(&pool).await?;

    Ok(pool)
}
