-- 書籍加入統計欄位（供 Leptos SSR 前端使用）
ALTER TABLE books ADD COLUMN favorite_count INTEGER NOT NULL DEFAULT 0; -- 收藏數
ALTER TABLE books ADD COLUMN view_count INTEGER NOT NULL DEFAULT 0;     -- 點擊數
ALTER TABLE books ADD COLUMN recommend_count INTEGER NOT NULL DEFAULT 0; -- 推薦數

-- 一般索引，加速排序/過濾
CREATE INDEX IF NOT EXISTS idx_books_favorite_count ON books(favorite_count DESC);
CREATE INDEX IF NOT EXISTS idx_books_view_count ON books(view_count DESC);
CREATE INDEX IF NOT EXISTS idx_books_recommend_count ON books(recommend_count DESC);
