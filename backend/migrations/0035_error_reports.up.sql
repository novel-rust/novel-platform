-- 章節錯誤回報
CREATE TABLE IF NOT EXISTS error_reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id INTEGER NOT NULL,
    chapter_id INTEGER,
    book_public_id INTEGER,
    chapter_public_id INTEGER,
    book_title TEXT NOT NULL DEFAULT '',
    chapter_title TEXT NOT NULL DEFAULT '',
    chapter_num INTEGER,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending', -- pending | resolved
    user_id INTEGER,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE INDEX IF NOT EXISTS idx_error_reports_status ON error_reports(status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_error_reports_book ON error_reports(book_id);
