-- 標籤精選：為 tags 表增加 is_featured 欄位
ALTER TABLE tags ADD COLUMN is_featured INTEGER NOT NULL DEFAULT 0;