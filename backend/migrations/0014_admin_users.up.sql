-- 後台管理員表（與前端會員表 users 分離）
-- users 表：前端會員（Leptos SSR 註冊、閱讀、收藏、推薦等）
-- admin_users 表：後台管理後台的管理員帳號（登入後台，JWT 認證）
CREATE TABLE IF NOT EXISTS admin_users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    email TEXT,
    status TEXT NOT NULL DEFAULT 'active', -- active, disabled
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- 建立索引
CREATE INDEX IF NOT EXISTS idx_admin_users_username ON admin_users(username);
CREATE INDEX IF NOT EXISTS idx_admin_users_status ON admin_users(status);
