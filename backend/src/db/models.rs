//! 資料模型 — 對應 SQLite 資料庫表結構
//!
//! 所有模型皆實作 `serde::Serialize / Deserialize`，方便 API 層序列化為 JSON。

use serde::{Deserialize, Serialize};

/// 書籍
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Book {
    pub id: i32,
    /// 對外公開 ID（前端 URL 使用，代替內部 id），採質數乘法混淆產生，10 位以內
    pub public_id: Option<i64>,
    pub title: String,
    pub author: String,
    pub cover: Option<String>,
    pub description: Option<String>,
    pub status: String,
    /// 是否隱藏（true = 前台不顯示，預設 false）
    pub is_hidden: bool,
    /// 是否為 18+ 內容（true = 前台封面需遮罩，後台手動設定，預設 false）
    pub is_adult: bool,
    /// 是否標記為經典（前台「緋色經典」列表，預設 false）
    pub is_classic: bool,
    pub word_count: i64,
    /// 所有章節的加權平均成人內容佔比（整數百分比 0–100）
    pub adult_ratio_avg: i64,
    /// 收藏數（供前端使用）
    pub favorite_count: i64,
    /// 點擊數（供前端使用）
    pub view_count: i64,
    /// 推薦數（供前端使用）
    pub recommend_count: i64,
    pub created_at: String,
    pub updated_at: String,
}

/// 章節
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Chapter {
    pub id: i32,
    /// 對外公開 ID（前端 URL 使用，代替內部 id），採質數乘法混淆產生，10 位以內
    pub public_id: Option<i64>,
    pub book_id: i32,
    pub chapter_num: i32,
    pub chapter_title: String,
    /// 是否隱藏（true = 前台不顯示，預設 false）
    pub is_hidden: bool,
    pub content_offset: i64,
    pub content_length: i64,
    pub word_count: i64,
    /// 成人內容佔比（整數百分比 0–100）
    pub adult_ratio: i64,
    /// 有效字元數（中文漢字 + 英數字，排除空白與標點）
    pub effective_char_count: i64,
    /// 被判定為成人段落的有效字元數（用於書籍加權平均）
    pub adult_effective_char_count: i64,
    pub created_at: String,
    /// 所屬卷名（空字串 = 未分卷）
    pub volume_name: String,
}

/// 後台管理員（後台登入，JWT 認證）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct AdminUser {
    pub id: i32,
    pub username: String,
    pub password_hash: String,
    pub email: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// 狀態：`active` / `disabled`
    pub status: String,
}

/// 前端會員（註冊、閱讀、收藏、推薦等）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct User {
    pub id: i32,
    pub username: String,
    pub password_hash: String,
    pub email: Option<String>,
    /// 用戶顯示名稱（暱稱，可為 null，未設定時顯示登錄名）
    pub nickname: Option<String>,
    /// 用戶頭像 URL（可為 null，未設定時前端顯示預設系統頭像）
    pub avatar_url: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// 用戶狀態：`active` / `disabled`
    pub status: String,
    /// 是否全部顯示 18+ 封面（會員偏好，預設 false = 逐本遮罩）
    pub show_adult_covers: bool,
}

/// 標籤（分組，書籍多選）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Tag {
    pub id: i32,
    pub name: String,
    pub group_name: String,
    pub group_sort_order: i32,
    pub sort_order: i32,
    pub is_featured: bool,
    pub is_enabled: bool,
    pub created_at: String,
}

/// 書架（用戶收藏）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct BookShelf {
    pub id: i32,
    pub user_id: i32,
    pub book_id: i32,
    pub created_at: String,
}

/// 首頁輪播圖（Banner）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Banner {
    pub id: i32,
    pub image_url: String,
    pub title: Option<String>,
    pub link_url: Option<String>,
    pub sort_order: i32,
    pub is_enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

// ---------------------------------------------------------------------------
// 爬蟲管理：來源網站、書籍爬取配置、爬取記錄
// ---------------------------------------------------------------------------

/// 來源網站配置
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CrawlSource {
    pub id: i32,
    pub name: String,
    pub base_url: String,
    pub content_selector: String,
    pub title_selector: Option<String>,
    pub list_selector: Option<String>,
    pub chapter_url_pattern: Option<String>,
    pub headers: Option<String>,
    pub is_enabled: bool,
    /// 是否改走外部 Sidecar 渲染通道（已知反爬網站）
    pub use_sidecar: bool,
    /// Referer 模式：list（預設）/ previous / auto / none
    pub referer_mode: String,
    pub created_at: String,
    pub updated_at: String,
}

/// 書籍爬取配置（將書籍與來源網站關聯）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CrawlBook {
    pub id: i32,
    pub book_id: i32,
    pub source_id: i32,
    pub source_book_id: String,
    pub source_book_url: Option<String>,
    pub start_chapter_title: Option<String>,
    pub end_chapter_title: Option<String>,
    pub is_enabled: bool,
    pub last_crawled_chapter_num: i32,
    pub last_crawled_at: Option<String>,
    pub crawl_count: i64,
    /// 下次允許爬取時間（UTC ISO8601），空 = 立即可爬
    pub next_crawl_at: Option<String>,
    /// 自動爬取間隔，如 '2H'、'1D'、'6H'；空 = 僅手動觸發，不自動重複
    pub crawl_interval: Option<String>,
    /// 上次成功爬取的章節 URL，供 previous/auto Referer 使用
    pub last_crawled_chapter_url: Option<String>,
    /// 是否啟用清洗（移除每行尾空格與自訂正則過濾），預設啟用
    pub clean_enabled: bool,
    /// 清洗時套用的自訂正則表達式，空 = 不套用
    pub clean_regex: Option<String>,
    /// 是否開啟簡體→繁體（臺灣）轉換，預設啟用
    pub convert_enabled: bool,
    pub created_at: String,
    pub updated_at: String,
}

/// 爬取記錄（每章爬取結果）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CrawlLog {
    pub id: i32,
    pub crawl_book_id: i32,
    pub chapter_num: i32,
    pub chapter_title: Option<String>,
    pub status: String,
    pub error_message: Option<String>,
    pub crawled_at: String,
}

/// 爬取記錄（含所屬書籍標題，供後台日誌頁顯示）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CrawlLogDetail {
    pub id: i32,
    pub crawl_book_id: i32,
    pub book_id: i32,
    pub book_title: String,
    pub chapter_num: i32,
    pub chapter_title: Option<String>,
    pub status: String,
    pub error_message: Option<String>,
    pub crawled_at: String,
}

/// 爬取狀態摘要（供前端列表與編輯表單顯示）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CrawlStatus {
    pub crawl_book_id: i32,
    pub book_id: i32,
    pub book_title: String,
    pub source_id: i32,
    pub source_name: String,
    pub source_book_id: String,
    pub source_book_url: Option<String>,
    pub start_chapter_title: Option<String>,
    pub end_chapter_title: Option<String>,
    pub is_enabled: bool,
    pub last_crawled_chapter_num: i32,
    pub last_crawled_at: Option<String>,
    pub crawl_count: i64,
    /// 下次允許爬取時間（UTC ISO8601），空 = 立即可爬
    pub next_crawl_at: Option<String>,
    /// 自動爬取間隔，如 '2H'、'1D'、'6H'；空 = 僅手動觸發
    pub crawl_interval: Option<String>,
    /// 是否啟用清洗（移除每行尾空格與自訂正則過濾），預設啟用
    pub clean_enabled: bool,
    /// 清洗時套用的自訂正則表達式，空 = 不套用
    pub clean_regex: Option<String>,
    /// 是否開啟簡體→繁體（臺灣）轉換，預設啟用
    pub convert_enabled: bool,
}

/// 爬蟲任務狀態（排隊中 / 執行中 / 已完成 / 失敗）
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct CrawlTaskRecord {
    pub id: i32,
    pub book_id: i32,
    pub chapter_index: i32,
    pub target_url: String,
    pub content_selector: String,
    pub crawl_book_id: Option<i32>,
    pub use_sidecar: bool,
    pub via_sidecar: bool,
    pub status: String,
    pub error_message: Option<String>,
    /// 任務類型：list（章節列表）/ chapter（章節內容）
    pub task_type: String,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}

/// 建立來源網站請求
#[derive(Debug, Deserialize)]
pub struct CreateCrawlSourceRequest {
    pub name: String,
    pub base_url: String,
    pub content_selector: String,
    pub title_selector: Option<String>,
    pub list_selector: Option<String>,
    pub chapter_url_pattern: Option<String>,
    pub headers: Option<String>,
    pub is_enabled: Option<bool>,
    /// 是否改走外部 Sidecar 渲染通道
    #[serde(default)]
    pub use_sidecar: Option<bool>,
    /// Referer 模式：list（預設）/ previous / auto / none
    #[serde(default)]
    pub referer_mode: Option<String>,
}

/// 更新來源網站請求
#[derive(Debug, Deserialize)]
pub struct UpdateCrawlSourceRequest {
    pub name: Option<String>,
    pub base_url: Option<String>,
    pub content_selector: Option<String>,
    pub title_selector: Option<String>,
    pub list_selector: Option<String>,
    pub chapter_url_pattern: Option<String>,
    pub headers: Option<String>,
    pub is_enabled: Option<bool>,
    /// 是否改走外部 Sidecar 渲染通道
    #[serde(default)]
    pub use_sidecar: Option<bool>,
    /// Referer 模式：list（預設）/ previous / auto / none
    #[serde(default)]
    pub referer_mode: Option<String>,
}

/// 建立書籍爬取配置請求
#[derive(Debug, Deserialize)]
pub struct CreateCrawlBookRequest {
    pub book_id: i32,
    pub source_id: i32,
    pub source_book_id: String,
    pub source_book_url: Option<String>,
    pub start_chapter_title: Option<String>,
    pub end_chapter_title: Option<String>,
    pub is_enabled: Option<bool>,
    /// 自動爬取間隔，如 '2H'、'1D'、'6H'；空 = 僅手動觸發
    pub crawl_interval: Option<String>,
    /// 是否啟用清洗（移除每行尾空格與自訂正則過濾），空 = 啟用
    pub clean_enabled: Option<bool>,
    /// 清洗時套用的自訂正則表達式，空 = 不套用
    pub clean_regex: Option<String>,
    /// 是否開啟簡體→繁體（臺灣）轉換，空 = 啟用
    pub convert_enabled: Option<bool>,
}

/// 更新書籍爬取配置請求
#[derive(Debug, Deserialize)]
pub struct UpdateCrawlBookRequest {
    pub book_id: Option<i32>,
    pub source_id: Option<i32>,
    pub source_book_id: Option<String>,
    pub source_book_url: Option<String>,
    pub start_chapter_title: Option<String>,
    pub end_chapter_title: Option<String>,
    pub is_enabled: Option<bool>,
    /// 自動爬取間隔，如 '2H'、'1D'、'6H'；空 = 僅手動觸發
    pub crawl_interval: Option<String>,
    /// 是否啟用清洗（移除每行尾空格與自訂正則過濾），空 = 不更新
    pub clean_enabled: Option<bool>,
    /// 清洗時套用的自訂正則表達式，空 = 不更新
    pub clean_regex: Option<String>,
    /// 是否開啟簡體→繁體（臺灣）轉換，空 = 不更新
    pub convert_enabled: Option<bool>,
}

/// 手動觸發單次爬取請求
#[derive(Debug, Deserialize)]
pub struct ManualCrawlRequest {
    pub crawl_book_id: i32,
}

/// 查詢爬取記錄請求
#[derive(Debug, Deserialize)]
pub struct ListCrawlLogsQuery {
    pub limit: Option<i32>,
    pub offset: Option<i32>,
}
