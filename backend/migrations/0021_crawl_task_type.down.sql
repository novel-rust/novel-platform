-- SQLite 3.35+ 支援 DROP COLUMN；舊版則以重建表格處理
ALTER TABLE crawl_tasks DROP COLUMN task_type;
