-- 輪播圖表（AM-13：首頁輪播圖管理）
-- id：自動遞增主鍵
-- image_url：圖片訪問 URL（如 /banners/xxx.jpg）
-- title：輪播圖標題（選填，顯示於圖片下方）
-- link_url：點擊跳轉網址（選填，空則不跳轉）
-- sort_order：排序權重，數字越小越前面
-- is_enabled：是否啟用顯示（0=禁用，1=啟用）
-- created_at：建立時間
-- updated_at：更新時間
CREATE TABLE IF NOT EXISTS banners (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    image_url TEXT NOT NULL,
    title TEXT,
    link_url TEXT,
    sort_order INTEGER NOT NULL DEFAULT 0,
    is_enabled INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_banners_sort ON banners(sort_order);
CREATE INDEX IF NOT EXISTS idx_banners_enabled ON banners(is_enabled);
