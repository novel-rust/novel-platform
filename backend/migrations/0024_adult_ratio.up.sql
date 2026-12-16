-- 章節成人內容佔比（整數百分比）與有效字元統計
ALTER TABLE chapters ADD COLUMN adult_ratio INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chapters ADD COLUMN effective_char_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE chapters ADD COLUMN adult_effective_char_count INTEGER NOT NULL DEFAULT 0;

-- 書籍層級：所有章節的加權平均成人內容佔比（整數百分比）
ALTER TABLE books ADD COLUMN adult_ratio_avg INTEGER NOT NULL DEFAULT 0;
