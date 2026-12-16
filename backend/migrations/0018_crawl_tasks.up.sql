-- 爬蟲任務狀態表：支援排隊中 / 執行中 / 已完成 / 失敗
CREATE TABLE IF NOT EXISTS crawl_tasks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id INTEGER NOT NULL,
    chapter_index INTEGER NOT NULL,
    target_url TEXT NOT NULL,
    content_selector TEXT NOT NULL,
    crawl_book_id INTEGER,
    use_sidecar INTEGER NOT NULL DEFAULT 0,   -- 1=直接走 Sidecar；0=Fast Path + 自動 fallback
    via_sidecar INTEGER NOT NULL DEFAULT 0,   -- 實際是否由 Sidecar 取得 HTML
    status TEXT NOT NULL DEFAULT 'queued',    -- queued / running / success / failed
    error_message TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    started_at TEXT,
    finished_at TEXT,
    FOREIGN KEY (crawl_book_id) REFERENCES crawl_books(id)
);

CREATE INDEX IF NOT EXISTS idx_crawl_tasks_status ON crawl_tasks(status);
CREATE INDEX IF NOT EXISTS idx_crawl_tasks_created_at ON crawl_tasks(created_at);
