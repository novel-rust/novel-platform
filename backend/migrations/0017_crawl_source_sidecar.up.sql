-- 來源網站可選啟用 Sidecar（外部渲染通道，供已知反爬網站使用）
-- 1 = 啟用：該來源的抓取改走外部 Sidecar（預設 http://127.0.0.1:3001/render）
-- 0 = 停用：使用 Fast Path（reqwest 直連）
ALTER TABLE crawl_sources ADD COLUMN use_sidecar INTEGER NOT NULL DEFAULT 0;
