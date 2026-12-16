-- 多維度書籍統計寬表（東八區時間桶 + 12 維度計數）
--
-- 採「隨附時間桶標識的惰性計算」：跨日/跨週(ISO)/跨月時，寫入端依
-- 目前桶 key 以 CASE 重置對應維度，讀取端亦比對桶 key 校正過期值，
-- 因此不依賴任何定時歸零腳本。book_id 對應 books.id（INTEGER）。
CREATE TABLE IF NOT EXISTS book_stats (
    book_id INTEGER PRIMARY KEY,

    -- 東八區時間桶標記
    day_key INTEGER NOT NULL DEFAULT 0,      -- 格式 YYYYMMDD，例如 20261123
    week_key TEXT NOT NULL DEFAULT '',       -- 格式 YYYY-Www，例如 '2026-W48'
    month_key INTEGER NOT NULL DEFAULT 0,    -- 格式 YYYYMM，例如 202611

    -- 1. 點擊數 (Views)
    views_day INTEGER NOT NULL DEFAULT 0,
    views_week INTEGER NOT NULL DEFAULT 0,
    views_month INTEGER NOT NULL DEFAULT 0,
    views_total INTEGER NOT NULL DEFAULT 0,

    -- 2. 收藏數 (Favorites，支援正負增量)
    favs_day INTEGER NOT NULL DEFAULT 0,
    favs_week INTEGER NOT NULL DEFAULT 0,
    favs_month INTEGER NOT NULL DEFAULT 0,
    favs_total INTEGER NOT NULL DEFAULT 0,

    -- 3. 推薦數 (Votes)
    votes_day INTEGER NOT NULL DEFAULT 0,
    votes_week INTEGER NOT NULL DEFAULT 0,
    votes_month INTEGER NOT NULL DEFAULT 0,
    votes_total INTEGER NOT NULL DEFAULT 0,

    updated_at INTEGER NOT NULL DEFAULT 0
);

-- 排行榜高頻查詢複合索引
CREATE INDEX IF NOT EXISTS idx_stats_day_views ON book_stats(day_key, views_day DESC);
CREATE INDEX IF NOT EXISTS idx_stats_week_views ON book_stats(week_key, views_week DESC);
CREATE INDEX IF NOT EXISTS idx_stats_month_votes ON book_stats(month_key, votes_month DESC);
CREATE INDEX IF NOT EXISTS idx_stats_total_favs ON book_stats(favs_total DESC);
