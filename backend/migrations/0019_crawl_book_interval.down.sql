-- 下遷移：移除 crawl_interval 與 next_crawl_at 欄位（透過重建表實作，相容舊版 SQLite）
BEGIN TRANSACTION;

CREATE TABLE crawl_books_backup (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    book_id INTEGER NOT NULL,
    source_id INTEGER NOT NULL,
    source_book_id TEXT NOT NULL,
    source_book_url TEXT,
    start_chapter_title TEXT,
    end_chapter_title TEXT,
    is_enabled INTEGER NOT NULL DEFAULT 1,
    last_crawled_chapter_num INTEGER DEFAULT 0,
    last_crawled_at TEXT,
    crawl_count INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (book_id) REFERENCES books(id),
    FOREIGN KEY (source_id) REFERENCES crawl_sources(id),
    UNIQUE(book_id, source_id)
);

INSERT INTO crawl_books_backup
SELECT id, book_id, source_id, source_book_id, source_book_url,
       start_chapter_title, end_chapter_title, is_enabled,
       last_crawled_chapter_num, last_crawled_at, crawl_count,
       created_at, updated_at
FROM crawl_books;

DROP TABLE crawl_books;

ALTER TABLE crawl_books_backup RENAME TO crawl_books;

CREATE INDEX IF NOT EXISTS idx_crawl_books_book ON crawl_books(book_id);
CREATE INDEX IF NOT EXISTS idx_crawl_books_source ON crawl_books(source_id);
CREATE INDEX IF NOT EXISTS idx_crawl_books_enabled ON crawl_books(is_enabled);

COMMIT;
