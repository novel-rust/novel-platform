-- 標籤排序：為 tags 表增加 sort_order 欄位
ALTER TABLE tags ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;