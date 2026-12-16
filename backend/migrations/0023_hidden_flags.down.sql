-- SQLite 3.35+ 支援 DROP COLUMN；先移除索引再移除欄位
DROP INDEX IF EXISTS idx_chapters_book_hidden;
DROP INDEX IF EXISTS idx_books_is_hidden;
ALTER TABLE chapters DROP COLUMN is_hidden;
ALTER TABLE books DROP COLUMN is_hidden;
