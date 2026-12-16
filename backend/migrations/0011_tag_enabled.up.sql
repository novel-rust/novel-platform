-- 標籤啟用/禁用：為 tags 表增加 is_enabled 欄位
ALTER TABLE tags ADD COLUMN is_enabled INTEGER NOT NULL DEFAULT 1;