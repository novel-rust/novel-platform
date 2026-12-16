-- 以實體關聯回填既有統計欄位，避免歷史資料的收藏數與實際書架不一致。
-- 之後每次加入／移除書架都會由 `recalc_book_favorite_count` 重新計算。
UPDATE books
SET favorite_count = (
    SELECT COUNT(*) FROM book_shelves bs WHERE bs.book_id = books.id
);
