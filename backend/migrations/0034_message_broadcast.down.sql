DROP INDEX IF EXISTS idx_message_states_message;
DROP TABLE IF EXISTS message_user_states;

CREATE TABLE messages_old (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id INTEGER NOT NULL,
    type TEXT NOT NULL DEFAULT 'system',
    title TEXT NOT NULL DEFAULT '',
    content TEXT NOT NULL DEFAULT '',
    is_read INTEGER NOT NULL DEFAULT 0 CHECK (is_read IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
);
INSERT INTO messages_old (id, user_id, type, title, content, is_read, created_at)
SELECT id, user_id, type, title, content, is_read, created_at FROM messages WHERE user_id IS NOT NULL;
DROP TABLE messages;
ALTER TABLE messages_old RENAME TO messages;
CREATE INDEX IF NOT EXISTS idx_messages_user ON messages(user_id);
CREATE INDEX IF NOT EXISTS idx_messages_user_read ON messages(user_id, is_read, created_at DESC);
