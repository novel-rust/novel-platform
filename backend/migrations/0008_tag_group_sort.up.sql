-- 標籤分組排序：為 tags 表增加 group_sort_order 欄位
ALTER TABLE tags ADD COLUMN group_sort_order INTEGER NOT NULL DEFAULT 0;