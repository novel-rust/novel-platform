-- 爬蟲任務類型：區分「章節列表」與「章節內容」兩階段任務
-- list   = 章節列表任務（抓清單，會衍生多個 chapter 任務）
-- chapter= 章節內容任務（抓單章正文）
ALTER TABLE crawl_tasks ADD COLUMN task_type TEXT NOT NULL DEFAULT 'chapter';
