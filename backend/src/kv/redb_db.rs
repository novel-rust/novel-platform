//! Redb 資料庫初始化與封裝
//!
//! 對應藍圖文檔：
//! - 高速 KV / 列表快取：Redb 存儲熱門排行榜、最新更新列表與高頻快取。

use redb::Database;
use std::path::Path;
use std::sync::Arc;

/// Redb Table 定義名稱（供 KV repository 使用）
pub const RANKINGS_TABLE_NAME: &str = "rankings";
pub const LATEST_UPDATES_TABLE_NAME: &str = "latest_updates";
pub const HOT_CACHE_TABLE_NAME: &str = "hot_cache";
pub const TAGS_TABLE_NAME: &str = "tags";
/// 搜尋關鍵字每日計數（key = `YYYY-MM-DD\u{1f}關鍵字`，value = 次數）
pub const SEARCH_STATS_TABLE_NAME: &str = "search_stats";

/// Redb 儲存包裝器（使用 Arc 共享資料庫連線）
#[derive(Clone)]
pub struct RedbStore {
    pub db: Arc<Database>,
}

impl RedbStore {
    /// 建立新的 RedbStore 實例
    pub fn new(db: Database) -> Self {
        Self {
            db: Arc::new(db),
        }
    }

    /// 開始寫入事務
    pub fn begin_write(
        &self,
    ) -> Result<redb::WriteTransaction, Box<dyn std::error::Error + Send + Sync>> {
        Ok(self.db.begin_write()?)
    }

    /// 開始讀取事務
    pub fn begin_read(
        &self,
    ) -> Result<redb::ReadTransaction, Box<dyn std::error::Error + Send + Sync>> {
        Ok(self.db.begin_read()?)
    }
}

/// 初始化 Redb 資料庫，開啟 `data/redb_db`
///
/// A-06：相容兩種佈局 —— 若 `db_path` 已是目錄（如 repo 佔位 `data/redb_db/`），
/// 則在其內建立 `redb.db` 檔案；否則將 `db_path` 本身作為檔案。
///
/// Redb 以獨佔檔案鎖（flock）保護資料庫，開發期熱重啟時舊進程可能尚未
/// 釋放鎖，此時 `Database::create` 會回傳 `DatabaseAlreadyOpen`。
/// 直接 panic 會讓新進程立刻退出、舊進程繼續服務（導致修改未生效）。
/// 故此處改為重試等待鎖釋放，最多重試 `REDB_LOCK_RETRY_MAX` 次。
pub async fn init_redb(db_path: &str) -> Result<RedbStore, redb::Error> {
    let db_path = if Path::new(db_path).is_dir() {
        Path::new(db_path).join("redb.db")
    } else {
        Path::new(db_path).to_path_buf()
    };

    // 確保資料目錄存在
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // 建立或開啟 Redb 資料庫；若舊進程仍持有檔案鎖則等待重試
    let mut last_err = None;
    for attempt in 1..=REDB_LOCK_RETRY_MAX {
        match Database::create(&db_path) {
            Ok(db) => return Ok(RedbStore::new(db)),
            Err(redb::DatabaseError::DatabaseAlreadyOpen) => {
                last_err = Some(redb::DatabaseError::DatabaseAlreadyOpen);
                log::warn!(
                    "redb database is locked by another process (attempt {}/{}), retrying in {}ms...",
                    attempt,
                    REDB_LOCK_RETRY_MAX,
                    REDB_LOCK_RETRY_DELAY_MS
                );
                tokio::time::sleep(std::time::Duration::from_millis(
                    REDB_LOCK_RETRY_DELAY_MS,
                ))
                .await;
            }
            Err(e) => return Err(e.into()),
        }
    }

    Err(last_err.expect("last_err must be set when retries are exhausted").into())
}

/// 取得鎖重試次數上限
const REDB_LOCK_RETRY_MAX: u32 = 20;

/// 取得鎖重試間隔（毫秒）
const REDB_LOCK_RETRY_DELAY_MS: u64 = 250;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_table_names() {
        // 驗證表格名稱常數正確
        assert_eq!(RANKINGS_TABLE_NAME, "rankings");
        assert_eq!(LATEST_UPDATES_TABLE_NAME, "latest_updates");
        assert_eq!(HOT_CACHE_TABLE_NAME, "hot_cache");
    }
}
