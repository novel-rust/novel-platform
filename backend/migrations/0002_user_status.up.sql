-- F-01：用戶狀態欄位（AM-11 用戶禁用/啟用）
-- active：正常；disabled：禁用（登入阻擋，見 F-04）
-- 舊資料預設 'active'；sqlx 以 _sqlx_migrations 追蹤已套用版本，不會重複執行。
ALTER TABLE users ADD COLUMN status TEXT NOT NULL DEFAULT 'active';
