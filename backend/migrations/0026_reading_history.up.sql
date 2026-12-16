-- 閱讀歷史（用戶最後閱讀進度）
CREATE TABLE IF NOT EXISTS reading_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    book_id INTEGER NOT NULL,
    chapter_num INTEGER NOT NULL DEFAULT 1,
    progress INTEGER NOT NULL DEFAULT 0 CHECK (progress BETWEEN 0 AND 100),
    last_read_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE,
    FOREIGN KEY (book_id) REFERENCES books(id) ON DELETE CASCADE,
    UNIQUE(user_id, book_id)
);

CREATE INDEX IF NOT EXISTS idx_reading_history_user ON reading_history(user_id);
CREATE INDEX IF NOT EXISTS idx_reading_history_user_read ON reading_history(user_id, last_read_at DESC);

-- 用戶書架（book_shelves 已在 0001 建立，此處僅補索引與唯一約束確認）
-- 若建表語句在舊資料庫中已存在，sqlx 會跳過（CREATE TABLE IF NOT EXISTS）。
CREATE INDEX IF NOT EXISTS idx_book_shelves_user_book ON book_shelves(user_id, book_id);
