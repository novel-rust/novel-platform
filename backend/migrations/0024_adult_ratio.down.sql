-- SQLite 3.35+ 支援 DROP COLUMN
ALTER TABLE books DROP COLUMN adult_ratio_avg;
ALTER TABLE chapters DROP COLUMN adult_effective_char_count;
ALTER TABLE chapters DROP COLUMN effective_char_count;
ALTER TABLE chapters DROP COLUMN adult_ratio;
