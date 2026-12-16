-- 以既有 `books` 的累計計數回填 `book_stats` 的 total 維度，
-- 讓多維度排行榜在既有書籍上立即有真實資料。
--
-- day / week / month 無法回溯歷史時間桶，保持 0（僅累積新發生的增量）。
-- book_id 對應 books.id。已有 book_stats 列者保持不變（冪等）。
INSERT OR IGNORE INTO book_stats (book_id, views_total, favs_total, votes_total, updated_at)
SELECT id, view_count, favorite_count, recommend_count, 0
FROM books;
