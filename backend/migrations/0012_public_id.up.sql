-- 書籍與章節加入 public_id（供前端 URL 使用，代替內部 id）
-- public_id 採質數乘法混淆（Multiplicative Hashing / Skip32 概念）產生，
-- 為 10 位以內正整數，且在 id < MOD 範圍內與 id 一對一映射，無碰撞。
ALTER TABLE books ADD COLUMN public_id BIGINT;
ALTER TABLE chapters ADD COLUMN public_id BIGINT;

-- 唯一索引（僅對非 NULL 值強制唯一，現有資料回填後皆會填滿）
CREATE UNIQUE INDEX IF NOT EXISTS idx_books_public_id_unique ON books(public_id) WHERE public_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_chapters_public_id_unique ON chapters(public_id) WHERE public_id IS NOT NULL;

-- 一般索引，加速依 public_id 查詢
CREATE INDEX IF NOT EXISTS idx_books_public_id ON books(public_id);
CREATE INDEX IF NOT EXISTS idx_chapters_public_id ON chapters(public_id);
