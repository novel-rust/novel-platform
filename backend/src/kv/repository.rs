//! Redb KV 讀寫封裝
//!
//! 對應藍圖文檔：
//! - 高速 KV / 列表快取：Redb 存儲熱門排行榜、最新更新列表與高頻快取。

use crate::kv::redb_db::{
    HOT_CACHE_TABLE_NAME, LATEST_UPDATES_TABLE_NAME, RANKINGS_TABLE_NAME, SEARCH_STATS_TABLE_NAME,
    TAGS_TABLE_NAME, RedbStore,
};
use redb::{ReadableTable, TableDefinition};
use std::sync::Arc;

/// Table 定義（用於 Redb 存取）
const RANKINGS_TABLE: TableDefinition<&str, &str> =
    TableDefinition::new(RANKINGS_TABLE_NAME);
const LATEST_UPDATES_TABLE: TableDefinition<&str, &str> =
    TableDefinition::new(LATEST_UPDATES_TABLE_NAME);
const HOT_CACHE_TABLE: TableDefinition<&str, &str> = TableDefinition::new(HOT_CACHE_TABLE_NAME);
const TAGS_TABLE: TableDefinition<&str, &str> = TableDefinition::new(TAGS_TABLE_NAME);
const SEARCH_STATS_TABLE: TableDefinition<&str, &str> =
    TableDefinition::new(SEARCH_STATS_TABLE_NAME);

/// 排行榜操作
pub struct RankingsRepo<'a> {
    store: &'a RedbStore,
}

impl<'a> RankingsRepo<'a> {
    pub fn new(store: &'a RedbStore) -> Self {
        Self { store }
    }

    /// 寫入排名（key=書籍 ID，value=書名）
    pub fn set_rank(
        &self,
        book_id: &str,
        title: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_write()?;
        {
            let mut table = txn.open_table(RANKINGS_TABLE)?;
            table.insert(book_id, title)?;
        }
        txn.commit()?;
        Ok(())
    }

    /// 讀取排名（key=書籍 ID）
    pub fn get_rank(
        &self,
        book_id: &str,
    ) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_read()?;
        let table = txn.open_table(RANKINGS_TABLE)?;
        if let Some(value) = table.get(book_id)? {
            Ok(Some(value.value().to_string()))
        } else {
            Ok(None)
        }
    }

    /// 移除排名
    pub fn remove_rank(
        &self,
        book_id: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_write()?;
        {
            let mut table = txn.open_table(RANKINGS_TABLE)?;
            table.remove(book_id)?;
        }
        txn.commit()?;
        Ok(())
    }

    /// 列出排名表的全部 key/value（供清空表等內部使用）
    pub fn list_all_ranks(
        &self,
    ) -> Result<Vec<(String, String)>, Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_read()?;
        let table = match txn.open_table(RANKINGS_TABLE) {
            Ok(t) => t,
            // 表尚未建立（從未寫入過資料）：回傳空列表，避免 500
            Err(_) => return Ok(Vec::new()),
        };
        let mut result = Vec::new();
        for entry in table.iter()? {
            let (key, value) = entry?;
            result.push((key.value().to_string(), value.value().to_string()));
        }
        Ok(result)
    }

    /// 列出排名表的分頁 key/value
    pub fn list_ranks(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<(String, String)>, Box<dyn std::error::Error + Send + Sync>> {
        let all = self.list_all_ranks()?;
        let total = all.len();
        let start = offset.min(total);
        let end = (start + limit).min(total);
        Ok(all[start..end].to_vec())
    }
}

/// 最新更新列表操作
pub struct LatestUpdatesRepo<'a> {
    store: &'a RedbStore,
}

impl<'a> LatestUpdatesRepo<'a> {
    pub fn new(store: &'a RedbStore) -> Self {
        Self { store }
    }

    /// 寫入最新更新（key=書籍 ID，value=更新時間或書名）
    pub fn set_latest_update(
        &self,
        book_id: &str,
        value: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_write()?;
        {
            let mut table = txn.open_table(LATEST_UPDATES_TABLE)?;
            table.insert(book_id, value)?;
        }
        txn.commit()?;
        Ok(())
    }

    /// 讀取最新更新
    pub fn get_latest_update(
        &self,
        book_id: &str,
    ) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_read()?;
        let table = txn.open_table(LATEST_UPDATES_TABLE)?;
        if let Some(value) = table.get(book_id)? {
            Ok(Some(value.value().to_string()))
        } else {
            Ok(None)
        }
    }

    /// 移除最新更新記錄
    pub fn remove_latest_update(
        &self,
        book_id: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_write()?;
        {
            let mut table = txn.open_table(LATEST_UPDATES_TABLE)?;
            table.remove(book_id)?;
        }
        txn.commit()?;
        Ok(())
    }

    /// 列出最新更新表的全部 key/value（供清空表等內部使用）
    pub fn list_all_latest_updates(
        &self,
    ) -> Result<Vec<(String, String)>, Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_read()?;
        let table = match txn.open_table(LATEST_UPDATES_TABLE) {
            Ok(t) => t,
            Err(_) => return Ok(Vec::new()),
        };
        let mut result = Vec::new();
        for entry in table.iter()? {
            let (key, value) = entry?;
            result.push((key.value().to_string(), value.value().to_string()));
        }
        Ok(result)
    }

    /// 列出最新更新表的分頁 key/value
    pub fn list_latest_updates(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<(String, String)>, Box<dyn std::error::Error + Send + Sync>> {
        let all = self.list_all_latest_updates()?;
        let total = all.len();
        let start = offset.min(total);
        let end = (start + limit).min(total);
        Ok(all[start..end].to_vec())
    }
}

/// 熱門快取操作
pub struct HotCacheRepo<'a> {
    store: &'a RedbStore,
}

impl<'a> HotCacheRepo<'a> {
    pub fn new(store: &'a RedbStore) -> Self {
        Self { store }
    }

    /// 寫入熱門快取（key=快取鍵，value=快取內容 JSON）
    pub fn set_hot_cache(
        &self,
        key: &str,
        value: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_write()?;
        {
            let mut table = txn.open_table(HOT_CACHE_TABLE)?;
            table.insert(key, value)?;
        }
        txn.commit()?;
        Ok(())
    }

    /// 讀取熱門快取
    pub fn get_hot_cache(
        &self,
        key: &str,
    ) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_read()?;
        let table = txn.open_table(HOT_CACHE_TABLE)?;
        if let Some(value) = table.get(key)? {
            Ok(Some(value.value().to_string()))
        } else {
            Ok(None)
        }
    }

    /// 移除熱門快取
    pub fn remove_hot_cache(
        &self,
        key: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_write()?;
        {
            let mut table = txn.open_table(HOT_CACHE_TABLE)?;
            table.remove(key)?;
        }
        txn.commit()?;
        Ok(())
    }

    /// 列出熱門快取表的全部 key/value（供清空表等內部使用）
    pub fn list_all_hot_cache(
        &self,
    ) -> Result<Vec<(String, String)>, Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_read()?;
        let table = match txn.open_table(HOT_CACHE_TABLE) {
            Ok(t) => t,
            Err(_) => return Ok(Vec::new()),
        };
        let mut result = Vec::new();
        for entry in table.iter()? {
            let (key, value) = entry?;
            result.push((key.value().to_string(), value.value().to_string()));
        }
        Ok(result)
    }

    /// 列出熱門快取表的分頁 key/value
    pub fn list_hot_cache(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<(String, String)>, Box<dyn std::error::Error + Send + Sync>> {
        let all = self.list_all_hot_cache()?;
        let total = all.len();
        let start = offset.min(total);
        let end = (start + limit).min(total);
        Ok(all[start..end].to_vec())
    }
}

/// 標籤快取操作
pub struct TagsRepo<'a> {
    store: &'a RedbStore,
}

impl<'a> TagsRepo<'a> {
    pub fn new(store: &'a RedbStore) -> Self {
        Self { store }
    }

    /// 寫入標籤快取（key=快取鍵，value=JSON 字串）
    pub fn set_tags_cache(
        &self,
        key: &str,
        value: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_write()?;
        {
            let mut table = txn.open_table(TAGS_TABLE)?;
            table.insert(key, value)?;
        }
        txn.commit()?;
        Ok(())
    }

    /// 讀取標籤快取
    pub fn get_tags_cache(
        &self,
        key: &str,
    ) -> Result<Option<String>, Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_read()?;
        let table = txn.open_table(TAGS_TABLE)?;
        if let Some(value) = table.get(key)? {
            Ok(Some(value.value().to_string()))
        } else {
            Ok(None)
        }
    }

    /// 移除標籤快取
    pub fn remove_tags_cache(
        &self,
        key: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_write()?;
        {
            let mut table = txn.open_table(TAGS_TABLE)?;
            table.remove(key)?;
        }
        txn.commit()?;
        Ok(())
    }

    /// 列出標籤表的全部 key/value（供清空表等內部使用）
    pub fn list_all_tags_cache(
        &self,
    ) -> Result<Vec<(String, String)>, Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_read()?;
        let table = match txn.open_table(TAGS_TABLE) {
            Ok(t) => t,
            Err(_) => return Ok(Vec::new()),
        };
        let mut result = Vec::new();
        for entry in table.iter()? {
            let (key, value) = entry?;
            result.push((key.value().to_string(), value.value().to_string()));
        }
        Ok(result)
    }

    /// 列出標籤表的分頁 key/value
    pub fn list_tags_cache(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<(String, String)>, Box<dyn std::error::Error + Send + Sync>> {
        let all = self.list_all_tags_cache()?;
        let total = all.len();
        let start = offset.min(total);
        let end = (start + limit).min(total);
        Ok(all[start..end].to_vec())
    }
}

/// 搜尋關鍵字每日計數（Redb）
pub struct SearchStatsRepo<'a> {
    store: &'a RedbStore,
}

impl<'a> SearchStatsRepo<'a> {
    pub fn new(store: &'a RedbStore) -> Self {
        Self { store }
    }

    /// 同一交易日、同一關鍵字次數 +1（讀寫在同一個 write transaction 內，避免競態）。
    pub fn increment(
        &self,
        day: &str,
        keyword: &str,
    ) -> Result<u64, Box<dyn std::error::Error + Send + Sync>> {
        let key = format!("{day}\u{1f}{keyword}");
        let txn = self.store.begin_write()?;
        let count = {
            let mut table = txn.open_table(SEARCH_STATS_TABLE)?;
            let current = table
                .get(key.as_str())?
                .map(|v| v.value().parse::<u64>().unwrap_or(0))
                .unwrap_or(0);
            let next = current + 1;
            table.insert(key.as_str(), next.to_string().as_str())?;
            next
        };
        txn.commit()?;
        Ok(count)
    }

    /// 列出指定日期的所有關鍵字與次數（未排序）。
    pub fn list_day(
        &self,
        day: &str,
    ) -> Result<Vec<(String, u64)>, Box<dyn std::error::Error + Send + Sync>> {
        let prefix = format!("{day}\u{1f}");
        let txn = self.store.begin_read()?;
        let table = match txn.open_table(SEARCH_STATS_TABLE) {
            Ok(t) => t,
            // 尚未有任何搜尋記錄
            Err(_) => return Ok(Vec::new()),
        };
        let mut rows = Vec::new();
        for entry in table.iter()? {
            let (key, value) = entry?;
            let key = key.value();
            if let Some(keyword) = key.strip_prefix(&prefix) {
                if let Ok(count) = value.value().parse::<u64>() {
                    rows.push((keyword.to_string(), count));
                }
            }
        }
        Ok(rows)
    }

    /// 刪除早於 `day` 的記錄（保留最近兩天）。
    pub fn prune_before(
        &self,
        day: &str,
    ) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        let txn = self.store.begin_write()?;
        let mut removed = 0usize;
        {
            let mut table = txn.open_table(SEARCH_STATS_TABLE)?;
            let stale: Vec<String> = table
                .iter()?
                .filter_map(|entry| entry.ok().map(|(k, _)| k.value().to_string()))
                .filter(|key| {
                    key.split('\u{1f}')
                        .next()
                        .map(|date| date < day)
                        .unwrap_or(false)
                })
                .collect();
            for key in stale {
                table.remove(key.as_str())?;
                removed += 1;
            }
        }
        txn.commit()?;
        Ok(removed)
    }
}

/// KV 存取入口，一次性提供四個 Repository
pub struct KvRepos<'a> {
    pub rankings: RankingsRepo<'a>,
    pub latest_updates: LatestUpdatesRepo<'a>,
    pub hot_cache: HotCacheRepo<'a>,
    pub tags: TagsRepo<'a>,
    pub search_stats: SearchStatsRepo<'a>,
}

impl<'a> KvRepos<'a> {
    pub fn new(store: &'a RedbStore) -> Self {
        Self {
            rankings: RankingsRepo::new(store),
            latest_updates: LatestUpdatesRepo::new(store),
            hot_cache: HotCacheRepo::new(store),
            tags: TagsRepo::new(store),
            search_stats: SearchStatsRepo::new(store),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn search_stats_increment_list_and_prune() {
        let dir = std::env::temp_dir().join(format!("novel-kv-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let store = crate::kv::init_redb(dir.join("redb.db").to_str().unwrap())
            .await
            .unwrap();
        let repos = KvRepos::new(&store);

        repos.search_stats.increment("2026-11-24", "都市").unwrap();
        repos.search_stats.increment("2026-11-24", "都市").unwrap();
        repos.search_stats.increment("2026-11-24", "玄幻").unwrap();
        repos.search_stats.increment("2026-11-23", "舊資料").unwrap();
        repos.search_stats.increment("2026-11-22", "更舊資料").unwrap();

        let mut day = repos.search_stats.list_day("2026-11-24").unwrap();
        day.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        assert_eq!(
            day,
            vec![("都市".to_string(), 2), ("玄幻".to_string(), 1)]
        );

        // 保留 11-23 之後（含）的資料，刪除 11-22
        assert_eq!(repos.search_stats.prune_before("2026-11-23").unwrap(), 1);
        assert!(repos.search_stats.list_day("2026-11-22").unwrap().is_empty());
        assert_eq!(repos.search_stats.list_day("2026-11-23").unwrap().len(), 1);
    }
}
