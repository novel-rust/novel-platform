-- 書籍全文檢索索引：書名、作者、作品簡介、標籤
-- 實際內容由 Rust 於啟動時重建（需先做繁簡正規化與 CJK 分詞）
CREATE VIRTUAL TABLE IF NOT EXISTS books_fts USING fts5(
    book_id UNINDEXED,
    title,
    author,
    description,
    tags,
    tokenize = 'unicode61 remove_diacritics 2'
);
