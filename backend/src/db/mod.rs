//! 資料庫模組 — SQLite 結構化資料存儲
//!
//! 提供 SQLite 連線初始化與存取層，對應藍圖文檔中的：
//! - SQLite (WAL 模式) 存儲書目、章節索引、用戶數據。

pub mod models;
pub mod reader_repository;
pub mod repository;
pub mod search;
pub mod sqlite;

pub use models::*;
pub use reader_repository::*;
pub use repository::*;
pub use sqlite::init_sqlite;
