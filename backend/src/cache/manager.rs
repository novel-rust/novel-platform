//! Moka 快取管理器
//!
//! 使用 `moka::future::Cache`，支援 TTL 與 TinyLFU 淘汰策略。
//! 提供熱門書籍快取（TTL 30 分鐘）、章節內容快取（TTL 30 分鐘）與
//! 書籍詳情／目錄快取（TTL 30 分鐘）。
//!
//! ## 章節快取雙重上限（2026-11）
//!
//! Moka 每個 cache 只支援一個 `max_capacity`，因此以 weigher 把
//! 「條目數」與「位元組數」兩個上限合併成單一成本：
//!
//! ```text
//! avg  = max_bytes / max_entries
//! cost = max(1, ceil((key.len + value.len) / avg))
//! max_capacity = max_entries
//! ```
//!
//! - 條目數永遠 ≤ `max_entries`
//! - 總位元組數 ≤ `max_bytes`（+ 單筆誤差）
//! - 小條目由條目數上限約束，大條目由位元組上限約束
//!
//! 上限來自 `data/config.toml` 的 `[cache.chapter]`，可由背景任務熱重載。
//!
//! ## 後台列表
//!
//! 早期以 `HashSet` 追蹤所有寫入過的 key（Moka 淘汰/TTL 不會移除），
//! 百萬章節下會無界增長。現改為直接迭代各 cache 的 `iter()`，不再另存一份。

use moka::future::Cache;
use serde::Serialize;
use std::sync::{Arc, RwLock};
use std::time::Duration;

/// 快取配置
#[derive(Clone, Debug)]
pub struct CacheConfig {
    pub hot_books_max_capacity: u64,
    pub hot_books_ttl: Duration,
    pub chapter_max_capacity: u64,
    /// 章節快取總容量上限（位元組）
    pub chapter_max_bytes: u64,
    pub chapter_ttl: Duration,
    pub details_max_capacity: u64,
    pub details_ttl: Duration,
    pub banners_max_capacity: u64,
    pub tags_max_capacity: u64,
    pub new_books_max_capacity: u64,
    pub curated_max_capacity: u64,
    pub updates_max_capacity: u64,
}

/// 章節快取的實際生效上限
#[derive(Clone, Copy, Debug)]
pub struct ChapterLimits {
    pub max_entries: u64,
    pub max_bytes: u64,
}

impl Default for ChapterLimits {
    fn default() -> Self {
        Self {
            max_entries: 10_000,
            max_bytes: 128 * 1024 * 1024,
        }
    }
}

impl ChapterLimits {
    fn normalized(self) -> Self {
        Self {
            max_entries: self.max_entries.max(1),
            max_bytes: self.max_bytes.max(1024 * 1024),
        }
    }

    /// 平均每條可用的位元組數
    fn avg_bytes(self) -> f64 {
        (self.max_bytes as f64 / self.max_entries as f64).max(1.0)
    }
}

/// 章節快取現況（供後台顯示）
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ChapterCacheStats {
    pub entries: u64,
    pub estimated_bytes: i64,
    pub max_entries: u64,
    pub max_bytes: u64,
}

/// C-01：排行榜快取 key（`limit` 不進 key，命中後切片）
pub fn rankings_key(rank_type: &str) -> String {
    format!("rankings:{rank_type}")
}

/// C-01：精選榜單快取 key
pub fn curated_key(list_type: &str) -> String {
    format!("curated:{list_type}")
}

/// C-01：書籍列表快取 key（`category_id=None` 時用 `all`）
pub fn books_list_key(category_id: Option<i32>, limit: i32, offset: i32) -> String {
    let category = category_id.map(|id| id.to_string()).unwrap_or_else(|| "all".to_string());
    format!("books:list:{category}:{limit}:{offset}")
}

/// 「猜你喜歡」個人化結果快取 key（`limit` 不進 key，命中後切片）。
pub fn for_you_key(user_id: i32) -> String {
    format!("foryou:{user_id}")
}

/// Moka 快取管理器
#[derive(Clone)]
pub struct CacheManager {
    hot_books: Cache<String, String>,
    chapters: Arc<RwLock<Cache<String, String>>>,
    chapter_limits: Arc<RwLock<ChapterLimits>>,
    /// 書籍詳情／目錄等結構化資料（TTL 30 分鐘）
    details: Cache<String, String>,
    banners: Cache<String, String>,
    tags: Cache<String, String>,
    new_books: Cache<String, String>,
    curated: Cache<String, String>,
    updates: Cache<String, String>,
    /// 每日搜尋推薦詞（前一日 Top 10；key 含日期，TTL 24 小時）
    search_suggestions: Cache<String, String>,
    /// 相似書籍（同標籤；TTL 1 天）
    related: Cache<String, String>,
    /// 「猜你喜歡」個人化結果（TTL 45 分鐘）
    for_you: Cache<String, String>,
}

impl CacheManager {
    /// 建立新的快取管理器，使用預設配置
    pub fn new() -> Self {
        Self::with_config(CacheConfig::default())
    }

    /// 使用自訂配置建立快取管理器
    pub fn with_config(config: CacheConfig) -> Self {
        let hot_books = Cache::builder()
            .max_capacity(config.hot_books_max_capacity)
            .time_to_live(config.hot_books_ttl)
            .build();
        let limits = ChapterLimits {
            max_entries: config.chapter_max_capacity,
            max_bytes: config.chapter_max_bytes,
        }
        .normalized();
        let chapters = build_chapter_cache(limits, config.chapter_ttl);
        let details = Cache::builder()
            .max_capacity(config.details_max_capacity)
            .time_to_live(config.details_ttl)
            .build();
        // banners 快取不設過期時間（不呼叫 time_to_live）
        let banners = Cache::builder()
            .max_capacity(config.banners_max_capacity)
            .build();
        // tags 快取不設過期時間
        let tags = Cache::builder()
            .max_capacity(config.tags_max_capacity)
            .build();
        // 新書精選快取不設過期時間（與 banners/tags 一致）
        let new_books = Cache::builder()
            .max_capacity(config.new_books_max_capacity)
            .build();
        // 精選榜單快取不設過期時間（與 banners/tags 一致）
        let curated = Cache::builder()
            .max_capacity(config.curated_max_capacity)
            .build();
        // 最近更新／完結列表快取（TTL 1 小時）
        let updates = Cache::builder()
            .max_capacity(config.updates_max_capacity)
            .time_to_live(Duration::from_secs(60 * 60))
            .build();
        let search_suggestions = Cache::builder()
            .max_capacity(8)
            .time_to_live(Duration::from_secs(24 * 60 * 60))
            .build();
        let related = Cache::builder()
            .max_capacity(2_000)
            .time_to_live(Duration::from_secs(24 * 60 * 60))
            .build();
        // 個人化推薦快取：以 user_id 為 key，15 萬活躍會員上限已足夠；
        // TTL 45 分鐘，兼顧行為新鮮度與重算成本。
        let for_you = Cache::builder()
            .max_capacity(50_000)
            .time_to_live(Duration::from_secs(45 * 60))
            .build();
        Self {
            hot_books,
            chapters: Arc::new(RwLock::new(chapters)),
            chapter_limits: Arc::new(RwLock::new(limits)),
            details,
            banners,
            tags,
            new_books,
            curated,
            updates,
            search_suggestions,
            related,
            for_you,
        }
    }

    /// 取得章節快取句柄（重建配置時會整份替換）
    fn chapters(&self) -> Cache<String, String> {
        match self.chapters.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// 熱重載章節快取上限（會重建 cache，既有條目清空）
    pub fn apply_chapter_limits(&self, max_entries: u64, max_bytes: u64) {
        let limits = ChapterLimits {
            max_entries,
            max_bytes,
        }
        .normalized();
        let cache = build_chapter_cache(limits, Duration::from_secs(30 * 60));
        match self.chapters.write() {
            Ok(mut guard) => *guard = cache,
            Err(poisoned) => *poisoned.into_inner() = cache,
        }
        match self.chapter_limits.write() {
            Ok(mut guard) => *guard = limits,
            Err(poisoned) => *poisoned.into_inner() = limits,
        }
        log::info!(
            "chapter cache limits applied: max_entries={}, max_bytes={}",
            limits.max_entries,
            limits.max_bytes
        );
    }

    /// 章節快取現況
    pub fn chapter_stats(&self) -> ChapterCacheStats {
        let cache = self.chapters();
        let mut estimated: i64 = 0;
        for (k, v) in cache.iter() {
            estimated += k.len() as i64 + v.len() as i64;
        }
        let limits = match self.chapter_limits.read() {
            Ok(guard) => *guard,
            Err(poisoned) => *poisoned.into_inner(),
        };
        ChapterCacheStats {
            entries: cache.entry_count(),
            estimated_bytes: estimated,
            max_entries: limits.max_entries,
            max_bytes: limits.max_bytes,
        }
    }

    /// 列出所有追蹤的快取 key（cache_type, key）
    pub fn list_all_keys(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (k, _) in self.hot_books.iter() {
            out.push(("hot_books".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.chapters().iter() {
            out.push(("chapters".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.details.iter() {
            out.push(("details".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.banners.iter() {
            out.push(("banners".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.tags.iter() {
            out.push(("tags".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.new_books.iter() {
            out.push(("new_books".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.curated.iter() {
            out.push(("curated".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.updates.iter() {
            out.push(("updates".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.search_suggestions.iter() {
            out.push(("search_suggestions".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.related.iter() {
            out.push(("related".to_string(), k.as_str().to_string()));
        }
        for (k, _) in self.for_you.iter() {
            out.push(("for_you".to_string(), k.as_str().to_string()));
        }
        out
    }

    /// 刪除指定 cache_type 的指定 key 快取
    pub async fn delete_key(&self, cache_type: &str, key: &str) {
        match cache_type {
            "hot_books" => {
                self.remove_hot_books(key).await;
            }
            "chapters" => {
                self.remove_chapter(key).await;
            }
            "details" => {
                self.remove_details(key).await;
            }
            "banners" => {
                self.remove_banners(key).await;
            }
            "tags" => {
                self.remove_tags(key).await;
            }
            "new_books" => {
                self.remove_new_books(key).await;
            }
            "curated" => {
                self.remove_curated(key).await;
            }
            "updates" => {
                self.remove_updates(key).await;
            }
            "search_suggestions" => {
                self.remove_search_suggestions(key).await;
            }
            "related" => {
                self.remove_related(key).await;
            }
            "for_you" => {
                self.remove_for_you(key).await;
            }
            _ => {}
        }
    }

    /// 清除指定 cache_type 的所有快取
    pub async fn clear_cache_type(&self, cache_type: &str) {
        let keys = self.list_all_keys();
        for (ct, k) in keys {
            if ct == cache_type {
                self.delete_key(&ct, &k).await;
            }
        }
    }

    /// 清除所有快取
    pub async fn clear_all_caches(&self) {
        let keys = self.list_all_keys();
        for (ct, k) in keys {
            self.delete_key(&ct, &k).await;
        }
        self.invalidate_all().await;
    }

    /// 估算所有快取的記憶體佔用（位元組）：所有 cache 的 key + value UTF-8 位元組總和。
    /// 僅供參考（不含 Moka 內部開銷）。
    pub fn estimate_memory(&self) -> i64 {
        let mut total: i64 = 0;
        for (k, v) in self.hot_books.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.chapters().iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.details.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.banners.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.tags.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.new_books.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.curated.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.updates.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.search_suggestions.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.related.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        for (k, v) in self.for_you.iter() {
            total += k.len() as i64 + v.len() as i64;
        }
        total
    }

    /// 熱門書籍快取：寫入
    pub async fn set_hot_books(&self, key: &str, value: String) {
        self.hot_books.insert(key.to_string(), value).await;
    }

    /// 熱門書籍快取：讀取
    pub async fn get_hot_books(&self, key: &str) -> Option<String> {
        self.hot_books.get(key).await
    }

    /// 熱門書籍快取：移除
    pub async fn remove_hot_books(&self, key: &str) {
        self.hot_books.invalidate(key).await;
    }

    /// 章節內容快取：寫入
    pub async fn set_chapter(&self, key: &str, value: String) {
        self.chapters().insert(key.to_string(), value).await;
    }

    /// 章節內容快取：讀取
    pub async fn get_chapter(&self, key: &str) -> Option<String> {
        self.chapters().get(key).await
    }

    /// 章節內容快取：移除
    pub async fn remove_chapter(&self, key: &str) {
        self.chapters().invalidate(key).await;
    }

    /// 詳情／目錄快取：寫入（TTL 30 分鐘）
    pub async fn set_details(&self, key: &str, value: String) {
        self.details.insert(key.to_string(), value).await;
    }

    /// 詳情／目錄快取：讀取
    pub async fn get_details(&self, key: &str) -> Option<String> {
        self.details.get(key).await
    }

    /// 詳情／目錄快取：移除
    pub async fn remove_details(&self, key: &str) {
        self.details.invalidate(key).await;
    }

    /// 輪播圖快取：寫入（無過期時間）
    pub async fn set_banners(&self, key: &str, value: String) {
        self.banners.insert(key.to_string(), value).await;
    }

    /// 輪播圖快取：讀取
    pub async fn get_banners(&self, key: &str) -> Option<String> {
        self.banners.get(key).await
    }

    /// 輪播圖快取：移除
    pub async fn remove_banners(&self, key: &str) {
        self.banners.invalidate(key).await;
    }

    /// 標籤快取：寫入
    pub async fn set_tags(&self, key: &str, value: String) {
        self.tags.insert(key.to_string(), value).await;
    }

    /// 標籤快取：讀取
    pub async fn get_tags(&self, key: &str) -> Option<String> {
        self.tags.get(key).await
    }

    /// 標籤快取：移除
    pub async fn remove_tags(&self, key: &str) {
        self.tags.invalidate(key).await;
    }

    /// 新書精選快取：寫入（無過期時間）
    pub async fn set_new_books(&self, key: &str, value: String) {
        self.new_books.insert(key.to_string(), value).await;
    }

    /// 新書精選快取：讀取
    pub async fn get_new_books(&self, key: &str) -> Option<String> {
        self.new_books.get(key).await
    }

    /// 新書精選快取：移除
    pub async fn remove_new_books(&self, key: &str) {
        self.new_books.invalidate(key).await;
    }

    /// 精選榜單快取：寫入（無過期時間）
    pub async fn set_curated(&self, key: &str, value: String) {
        self.curated.insert(key.to_string(), value).await;
    }

    /// 精選榜單快取：讀取
    pub async fn get_curated(&self, key: &str) -> Option<String> {
        self.curated.get(key).await
    }

    /// 精選榜單快取：移除
    pub async fn remove_curated(&self, key: &str) {
        self.curated.invalidate(key).await;
    }

    /// 最近更新／完結列表快取：寫入（TTL 1 小時）
    pub async fn set_updates(&self, key: &str, value: String) {
        self.updates.insert(key.to_string(), value).await;
    }

    /// 最近更新／完結列表快取：讀取
    pub async fn get_updates(&self, key: &str) -> Option<String> {
        self.updates.get(key).await
    }

    /// 最近更新／完結列表快取：移除
    pub async fn remove_updates(&self, key: &str) {
        self.updates.invalidate(key).await;
    }

    /// 每日搜尋推薦詞快取：寫入
    pub async fn set_search_suggestions(&self, key: &str, value: String) {
        self.search_suggestions.insert(key.to_string(), value).await;
    }

    /// 每日搜尋推薦詞快取：讀取
    pub async fn get_search_suggestions(&self, key: &str) -> Option<String> {
        self.search_suggestions.get(key).await
    }

    /// 每日搜尋推薦詞快取：移除
    pub async fn remove_search_suggestions(&self, key: &str) {
        self.search_suggestions.invalidate(key).await;
    }

    /// 相似書籍快取：寫入（TTL 1 天）
    pub async fn set_related(&self, key: &str, value: String) {
        self.related.insert(key.to_string(), value).await;
    }

    /// 相似書籍快取：讀取
    pub async fn get_related(&self, key: &str) -> Option<String> {
        self.related.get(key).await
    }

    /// 相似書籍快取：移除
    pub async fn remove_related(&self, key: &str) {
        self.related.invalidate(key).await;
    }

    /// 「猜你喜歡」快取：寫入（TTL 45 分鐘）
    pub async fn set_for_you(&self, key: &str, value: String) {
        self.for_you.insert(key.to_string(), value).await;
    }

    /// 「猜你喜歡」快取：讀取
    pub async fn get_for_you(&self, key: &str) -> Option<String> {
        self.for_you.get(key).await
    }

    /// 「猜你喜歡」快取：移除（書架異動時立即失效）
    pub async fn remove_for_you(&self, key: &str) {
        self.for_you.invalidate(key).await;
    }

    /// 清除所有快取
    pub async fn invalidate_all(&self) {
        self.hot_books.invalidate_all();
        self.chapters().invalidate_all();
        self.details.invalidate_all();
        self.banners.invalidate_all();
        self.tags.invalidate_all();
        self.new_books.invalidate_all();
        self.curated.invalidate_all();
        self.updates.invalidate_all();
        self.search_suggestions.invalidate_all();
        self.related.invalidate_all();
        self.for_you.invalidate_all();
    }

    /// C-03：僅清除熱門書快取（書籍異動時用，不影響章節內容快取）
    pub async fn invalidate_hot_books_all(&self) {
        self.hot_books.invalidate_all();
    }

    /// 書籍公開頁面快取失效：書籍異動或隱藏切換時，清除所有可能顯示該書的公開快取。
    /// 註：updates 快取不在此處清除，避免每次書籍/章節異動都導致首頁 updates 緩存全失效。
    /// updates 採 TTL 1 小時自動過期，並在創建章節/更新書籍時由業務邏輯視需要 selective 失效。
    pub async fn invalidate_public_book_caches(&self) {
        self.hot_books.invalidate_all();
        self.chapters().invalidate_all();
        self.details.invalidate_all();
        self.new_books.invalidate_all();
        self.curated.invalidate_all();
        // 推薦結果快取的是書籍摘要（標題／封面／18+ 等），書籍異動時一併失效
        self.for_you.invalidate_all();
    }

    /// 書籍欄位（標題／封面／18+ 旗標等）異動時，清除首頁「最新更新」列表快取。
    pub async fn invalidate_updates_all(&self) {
        self.updates.invalidate_all();
    }

    /// 章節公開頁面快取失效：章節異動或隱藏切換時，清除章節內容與目錄／詳情快取。
    pub async fn invalidate_public_chapter_caches(&self) {
        self.chapters().invalidate_all();
        self.details.invalidate_all();
    }
}

/// 以雙重上限建立章節 cache（見模組文件）
fn build_chapter_cache(limits: ChapterLimits, ttl: Duration) -> Cache<String, String> {
    let avg = limits.avg_bytes();
    let max_entries = limits.max_entries;
    Cache::builder()
        .max_capacity(max_entries)
        .weigher(move |k: &String, v: &String| -> u32 {
            let bytes = (k.len() + v.len()) as f64;
            let cost = (bytes / avg).ceil();
            cost.clamp(1.0, u32::MAX as f64) as u32
        })
        .time_to_live(ttl)
        .build()
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            hot_books_max_capacity: 10_000,
            hot_books_ttl: Duration::from_secs(30 * 60), // 30 分鐘
            chapter_max_capacity: 10_000,
            chapter_max_bytes: 128 * 1024 * 1024, // 128 MiB
            chapter_ttl: Duration::from_secs(30 * 60), // 30 分鐘
            details_max_capacity: 5_000,
            details_ttl: Duration::from_secs(30 * 60), // 30 分鐘
            banners_max_capacity: 1_000,
            tags_max_capacity: 1_000,
            new_books_max_capacity: 1_000,
            curated_max_capacity: 1_000,
            updates_max_capacity: 1_000,
        }
    }
}

impl Default for CacheManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 熱門書快取：寫入後可讀取，刪除後 miss
    #[tokio::test]
    async fn test_hot_books_cache() {
        let cache = CacheManager::new();
        cache.set_hot_books("k1", "v1".to_string()).await;
        assert_eq!(cache.get_hot_books("k1").await, Some("v1".to_string()));
        cache.remove_hot_books("k1").await;
        assert_eq!(cache.get_hot_books("k1").await, None);
    }

    /// 章節快取：寫入後可讀取，刪除後 miss
    #[tokio::test]
    async fn test_chapter_cache() {
        let cache = CacheManager::new();
        cache.set_chapter("c1", "content".to_string()).await;
        assert_eq!(cache.get_chapter("c1").await, Some("content".to_string()));
        cache.remove_chapter("c1").await;
        assert_eq!(cache.get_chapter("c1").await, None);
    }

    /// C-03：清熱門書不影響章節快取
    #[tokio::test]
    async fn test_invalidate_hot_books_only() {
        let cache = CacheManager::new();
        cache.set_hot_books("k1", "v1".to_string()).await;
        cache.set_chapter("c1", "content".to_string()).await;
        cache.invalidate_hot_books_all().await;
        assert_eq!(cache.get_hot_books("k1").await, None, "hot cache should miss after invalidate");
        assert_eq!(
            cache.get_chapter("c1").await,
            Some("content".to_string()),
            "chapter cache should be unaffected"
        );
    }

    /// 詳情／目錄快取：寫入後可讀取，刪除後 miss
    #[tokio::test]
    async fn test_details_cache() {
        let cache = CacheManager::new();
        cache.set_details("bookinfo:123", "{}".to_string()).await;
        assert_eq!(cache.get_details("bookinfo:123").await, Some("{}".to_string()));
        cache.remove_details("bookinfo:123").await;
        assert_eq!(cache.get_details("bookinfo:123").await, None);
    }

    /// C-04：TTL 過期後 miss（短 TTL 100ms）
    #[tokio::test]
    async fn test_hot_books_ttl_expiry() {
        let config = CacheConfig {
            hot_books_max_capacity: 100,
            hot_books_ttl: Duration::from_millis(100),
            chapter_max_capacity: 100,
            chapter_ttl: Duration::from_secs(60),
            banners_max_capacity: 1_000,
            ..CacheConfig::default()
        };
        let cache = CacheManager::with_config(config);
        cache.set_hot_books("ttl-key", "v".to_string()).await;
        assert_eq!(cache.get_hot_books("ttl-key").await, Some("v".to_string()));
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(cache.get_hot_books("ttl-key").await, None, "should miss after TTL expiry");
    }

    /// 雙重上限：位元組上限比條目數先觸發時，條目數應被壓縮
    #[tokio::test]
    async fn test_chapter_cache_byte_limit() {
        let cache = CacheManager::new();
        // 1 MiB（normalized 的下限）/ 100 條 → 平均每條約 10 KiB
        // 每條 64 KiB → 權重約 7 → 實際只能放約 14 條，遠低於 100
        cache.apply_chapter_limits(100, 1024 * 1024);

        for i in 0..100 {
            cache
                .set_chapter(&format!("k{i}"), "x".repeat(64 * 1024))
                .await;
        }
        // 讓 Moka 執行淘汰
        cache.chapters().run_pending_tasks().await;

        let stats = cache.chapter_stats();        assert!(
            stats.entries < 30,
            "entries should be capped by bytes, got {}",
            stats.entries
        );
        assert!(
            stats.estimated_bytes <= 1024 * 1024 + 64 * 1024,
            "estimated bytes should stay near cap, got {}",
            stats.estimated_bytes
        );
    }

    /// 雙重上限：小條目時由條目數上限約束
    #[tokio::test]
    async fn test_chapter_cache_entry_limit() {
        let cache = CacheManager::new();
        // 平均每條 1 MiB / 100 = 10 KiB；每條僅數十位元組 → 權重 1
        cache.apply_chapter_limits(100, 1024 * 1024);

        for i in 0..1_000 {
            cache.set_chapter(&format!("k{i}"), "v".repeat(10)).await;
        }
        cache.chapters().run_pending_tasks().await;

        let stats = cache.chapter_stats();        assert!(
            stats.entries <= 100,
            "entries should be capped by count, got {}",
            stats.entries
        );
    }

    /// 動態調整上限後，統計值應反映新配置
    #[tokio::test]
    async fn test_chapter_limits_applied() {
        let cache = CacheManager::new();
        cache.apply_chapter_limits(123, 4 * 1024 * 1024);
        let stats = cache.chapter_stats();
        assert_eq!(stats.max_entries, 123);
        assert_eq!(stats.max_bytes, 4 * 1024 * 1024);

        // 重建 cache，原有條目清空
        cache.set_chapter("a", "b".to_string()).await;
        cache.apply_chapter_limits(10, 2 * 1024 * 1024);
        assert_eq!(cache.get_chapter("a").await, None);
    }
}
