-- 會員每日推薦記錄：每本書、每位會員、每天（東八區 YYYYMMDD）僅能推薦一次。
-- 以 UNIQUE 約束在資料庫層面保證冪等，避免刷新頁面重複累加推薦數。
CREATE TABLE IF NOT EXISTS book_votes (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    book_id INTEGER NOT NULL,
    day_key INTEGER NOT NULL,              -- 東八區 day_key，格式 YYYYMMDD
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE(user_id, book_id, day_key)
);

CREATE INDEX IF NOT EXISTS idx_book_votes_user_day ON book_votes(user_id, day_key);
