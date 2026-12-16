-- 書籍可選標籤（多選）+ 分組：tags 表、book_tags 關聯表
CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    group_name TEXT NOT NULL DEFAULT '其他',
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS book_tags (
    book_id INTEGER NOT NULL,
    tag_id INTEGER NOT NULL,
    PRIMARY KEY (book_id, tag_id),
    FOREIGN KEY (book_id) REFERENCES books(id) ON DELETE CASCADE,
    FOREIGN KEY (tag_id) REFERENCES tags(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_book_tags_book ON book_tags(book_id);
CREATE INDEX IF NOT EXISTS idx_book_tags_tag ON book_tags(tag_id);

-- 預設大量標籤（分組：題材 / 情節 / 風格 / 角色 / 特殊）
INSERT OR IGNORE INTO tags (name, group_name) VALUES
  -- 題材
  ('都市', '題材'), ('校園', '題材'), ('玄幻', '題材'), ('仙俠', '題材'),
  ('科幻', '題材'), ('歷史', '題材'), ('軍事', '題材'), ('遊戲', '題材'),
  ('懸疑', '題材'), ('恐怖', '題材'), ('冒險', '題材'), ('武俠', '題材'),
  ('言情', '題材'), ('女性向', '題材'),
  -- 情節
  ('無敵流', '情節'), ('升級流', '情節'), ('穿越', '情節'), ('重生', '情節'),
  ('系統', '情節'), ('簽到', '情節'), ('直播', '情節'), ('美食', '情節'),
  ('種田', '情節'), ('商戰', '情節'), ('復仇', '情節'), ('奪嫡', '情節'),
  -- 風格
  ('爽文', '風格'), ('慢熱', '風格'), ('熱血', '風格'), ('治癒', '風格'),
  ('搞笑', '風格'), ('虐戀', '風格'), ('甜蜜', '風格'), ('黑暗', '風格'),
  ('諜戰', '風格'), ('正劇', '風格'),
  -- 角色
  ('學霸', '角色'), ('兵王', '角色'), ('醫生', '角色'), ('警察', '角色'),
  ('企業家', '角色'), ('修仙者', '角色'), ('殺手', '角色'), ('學生', '角色'),
  ('皇帝', '角色'), ('女強', '角色'),
  -- 特殊
  ('後宮', '特殊'), ('單女主', '特殊'), ('無女主', '特殊'),
  ('完結', '特殊'), ('連載', '特殊'), ('短篇', '特殊');
