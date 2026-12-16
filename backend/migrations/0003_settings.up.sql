-- G-01：站點設置鍵值表（AM-12 站點標題/描述持久化）
-- key：設置鍵（如 site_title、site_description）；value：設置值（TEXT）
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
