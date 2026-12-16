-- 每本書可獨立設定文字清洗與簡繁轉換
ALTER TABLE crawl_books ADD COLUMN clean_enabled INTEGER NOT NULL DEFAULT 1;   -- 1=啟用清洗，0=不清洗
ALTER TABLE crawl_books ADD COLUMN clean_regex TEXT;                            -- 自訂正則過濾規則，空 = 不套用
ALTER TABLE crawl_books ADD COLUMN convert_enabled INTEGER NOT NULL DEFAULT 1;  -- 1=轉簡→繁（臺灣），0=不轉換
