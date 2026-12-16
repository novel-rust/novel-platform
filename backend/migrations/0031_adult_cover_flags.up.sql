-- 18+ 內容封面遮罩相關旗標
-- books.is_adult：後台「書籍管理」手動標記，1 = 前台封面需遮罩（預設 0 = 關閉）
-- users.show_adult_covers：會員偏好，1 = 全部 18+ 封面直接顯示（免逐本點開）
ALTER TABLE books ADD COLUMN is_adult INTEGER NOT NULL DEFAULT 0;
ALTER TABLE users ADD COLUMN show_adult_covers INTEGER NOT NULL DEFAULT 0;
