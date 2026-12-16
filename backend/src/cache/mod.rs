//! 記憶體快取層 — Moka 高效能併發快取
//!
//! 對應藍圖文檔：
//! - 記憶體快取層：Moka，高效能併發記憶體快取，支援 TTL 與 TinyLFU 淘汰策略。
//! - 熱門書籍快取：TTL 30 分鐘
//! - 章節內容快取：TTL 1 小時

pub mod manager;

pub use manager::CacheManager;
pub use manager::CacheConfig;
pub use manager::ChapterCacheStats;
pub use manager::{books_list_key, curated_key, for_you_key, rankings_key};
