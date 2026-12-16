-- 書籍／章節隱藏旗標：1 = 隱藏（前台不顯示），0 = 顯示（預設）
ALTER TABLE books ADD COLUMN is_hidden INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chapters ADD COLUMN is_hidden INTEGER NOT NULL DEFAULT 0;

-- 前台查詢常用：只取未隱藏的書籍與章節
CREATE INDEX IF NOT EXISTS idx_books_is_hidden ON books(is_hidden);
CREATE INDEX IF NOT EXISTS idx_chapters_book_hidden ON chapters(book_id, is_hidden);
