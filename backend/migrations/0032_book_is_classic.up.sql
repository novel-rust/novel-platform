-- 經典標記：後台「書籍管理」勾選後，前台「緋色經典」列出這些書籍
ALTER TABLE books ADD COLUMN is_classic INTEGER NOT NULL DEFAULT 0;
CREATE INDEX IF NOT EXISTS idx_books_is_classic ON books(is_classic);
