-- SQLite 3.35+ 支援 DROP COLUMN；舊版則以重建表格處理
ALTER TABLE crawl_books DROP COLUMN clean_enabled;
ALTER TABLE crawl_books DROP COLUMN clean_regex;
ALTER TABLE crawl_books DROP COLUMN convert_enabled;
