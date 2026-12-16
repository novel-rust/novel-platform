DROP INDEX IF EXISTS idx_error_reports_ip_created;
ALTER TABLE error_reports DROP COLUMN ip;
