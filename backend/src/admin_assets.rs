//! 管理後台靜態檔嵌入
//!
//! 使用 `rust-embed` 將 shadcn-admin 編譯產物（`frontend-admin/dist/`）
//! 打包進後端二進制，實現單一執行檔部署。
//!
//! 對應藍圖文檔：
//! - 單一執行檔部署：透過 `rust-embed`，將管理後台與編譯後的後端程式碼打包成單一 Binary。

use rust_embed::RustEmbed;

/// 嵌入式管理後台靜態檔
///
/// `#[folder = "../frontend-admin/dist"]` 指向 shadcn-admin 的建構輸出目錄。
/// 實際的 React 後台會在後續 ADMIN 階段使用 `npm run build` 產出到此目錄。
#[derive(RustEmbed)]
#[folder = "../frontend-admin/dist"]
pub struct AdminAssets;
