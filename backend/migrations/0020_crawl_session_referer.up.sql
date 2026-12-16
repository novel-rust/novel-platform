-- 爬取 Session 與 Referer 支援
-- last_crawled_chapter_url：上次成功爬取的章節 URL，供 previous/auto Referer 使用
-- referer_mode：list（預設）/ previous / auto / none
ALTER TABLE crawl_books ADD COLUMN last_crawled_chapter_url TEXT;
ALTER TABLE crawl_sources ADD COLUMN referer_mode TEXT NOT NULL DEFAULT 'list';

CREATE INDEX IF NOT EXISTS idx_crawl_books_last_chapter_url
  ON crawl_books(last_crawled_chapter_url)
  WHERE last_crawled_chapter_url IS NOT NULL;
