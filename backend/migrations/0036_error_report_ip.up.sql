-- 錯誤回報：記錄提交者 IP（訪客每日限 1 條）
ALTER TABLE error_reports ADD COLUMN ip TEXT;
CREATE INDEX IF NOT EXISTS idx_error_reports_ip_created ON error_reports(ip, created_at);
