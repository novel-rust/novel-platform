-- 精選榜單：強力推薦 / 新書精選 / 經典完結（後台可管理、排序）
CREATE TABLE IF NOT EXISTS curated_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    list_type TEXT NOT NULL CHECK (list_type IN ('strongly', 'new', 'classic')),
    book_id INTEGER NOT NULL REFERENCES books(id) ON DELETE CASCADE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    UNIQUE (list_type, book_id)
);

CREATE INDEX IF NOT EXISTS idx_curated_list ON curated_items(list_type, sort_order);
