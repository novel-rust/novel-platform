//! KV 快取模組 — Redb 高速鍵值儲存
//!
//! 對應藍圖文檔：
//! - 高速 KV / 列表快取：Redb 存儲熱門排行榜、最新更新列表與高頻快取。

pub mod redb_db;
pub mod repository;

pub use redb_db::init_redb;
pub use redb_db::RedbStore;
pub use repository::KvRepos;
