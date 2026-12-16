-- 爬取間隔設定：支援自動排程，避免無意義過度爬取
-- crawl_interval 格式範例：'2H'（2 小時）、'1D'（1 天）、'6H'（6 小時）
-- 空值表示不自動重複，僅手動觸發
ALTER TABLE crawl_books ADD COLUMN next_crawl_at TEXT;   -- 下次允許爬取時間（UTC ISO8601），空 = 立即可爬
ALTER TABLE crawl_books ADD COLUMN crawl_interval TEXT;  -- 間隔規則，如 '2H'、'1D'，空 = 僅手動

CREATE INDEX IF NOT EXISTS idx_crawl_books_next_crawl ON crawl_books(next_crawl_at) WHERE next_crawl_at IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_crawl_books_interval ON crawl_books(crawl_interval) WHERE crawl_interval IS NOT NULL AND crawl_interval != '';
