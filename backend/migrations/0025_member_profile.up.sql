-- 會員個人資料欄位（讀者前台）
-- nickname：顯示名稱；avatar_url：頭像路徑；last_login_at：最後登入時間
ALTER TABLE users ADD COLUMN nickname TEXT;
ALTER TABLE users ADD COLUMN avatar_url TEXT;
ALTER TABLE users ADD COLUMN last_login_at TEXT;
