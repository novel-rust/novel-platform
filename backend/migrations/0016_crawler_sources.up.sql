-- 來源網站表：配置復數來源站點
CREATE TABLE IF NOT EXISTS crawl_sources (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,           -- 來源名稱，如「起點中文網」
    base_url TEXT NOT NULL,              -- 基礎 URL，如 https://www.qidian.com
    content_selector TEXT NOT NULL,      -- 正文 CSS 選擇器，如 #content
    title_selector TEXT,                 -- 標題 CSS 選擇器，如 h1.chapter-title
    list_selector TEXT,                  -- 章節列表 CSS 選擇器
    chapter_url_pattern TEXT,            -- 章節 URL 模板，如 /chapter/{id}
    headers TEXT,                        -- JSON 格式的請求標頭（User-Agent 等）
    is_enabled INTEGER NOT NULL DEFAULT 1, -- 1=啟用, 0=停用
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_crawl_sources_enabled ON crawl_sources(is_enabled);

-- 書籍爬取配置表：將書籍與來源網站關聯
CREATE TABLE IF NOT EXISTS crawl_books (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id INTEGER NOT NULL,            -- 對應 books.id
    source_id INTEGER NOT NULL,          -- 對應 crawl_sources.id
    source_book_id TEXT NOT NULL,        -- 來源站點上的書籍 ID（供抓取章節列表用）
    source_book_url TEXT,                -- 來源站點書籍頁 URL
    start_chapter_title TEXT,            -- 開始爬取章節標題（空=全量/最新）
    end_chapter_title TEXT,              -- 結束爬取章節標題（空=全量/最新）
    is_enabled INTEGER NOT NULL DEFAULT 1, -- 1=啟用自動爬取, 0=停用
    last_crawled_chapter_num INTEGER DEFAULT 0, -- 最後爬取章節號，用於續爬
    last_crawled_at TEXT,                -- 最後爬取時間
    crawl_count INTEGER NOT NULL DEFAULT 0, -- 已爬取章節數
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (book_id) REFERENCES books(id),
    FOREIGN KEY (source_id) REFERENCES crawl_sources(id),
    UNIQUE(book_id, source_id)
);

CREATE INDEX IF NOT EXISTS idx_crawl_books_book ON crawl_books(book_id);
CREATE INDEX IF NOT EXISTS idx_crawl_books_source ON crawl_books(source_id);
CREATE INDEX IF NOT EXISTS idx_crawl_books_enabled ON crawl_books(is_enabled);

-- 爬取記錄表：記錄每次爬取任務的執行情況
CREATE TABLE IF NOT EXISTS crawl_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    crawl_book_id INTEGER NOT NULL,      -- 對應 crawl_books.id
    chapter_num INTEGER NOT NULL,        -- 章節號
    chapter_title TEXT,                  -- 章節標題
    status TEXT NOT NULL,                -- success / failed / skipped
    error_message TEXT,                  -- 錯誤訊息
    crawled_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (crawl_book_id) REFERENCES crawl_books(id)
);

CREATE INDEX IF NOT EXISTS idx_crawl_logs_crawl_book ON crawl_logs(crawl_book_id);
CREATE INDEX IF NOT EXISTS idx_crawl_logs_crawled_at ON crawl_logs(crawled_at);
