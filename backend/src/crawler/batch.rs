//! 批次爬取協調器：根據 crawl_books 配置，依序爬取章節
//!
//! 支援從 last_crawled_chapter_num + 1 開始續爬，
//! 以及依 start_chapter_title / end_chapter_title 限定章節範圍。

use crate::crawler::assign_chapter_numbers;
use crate::crawler::fetcher::{fetch_html_with_fallback, ValidateMode};
use crate::crawler::locale::TwLocalizer;
use crate::crawler::sanitizer::{
    extract_clean_and_localize, CrawlTextOptions, transform_title,
};
use crate::crawler::CrawlerManager;
use crate::db::models::*;
use crate::db::repository::*;
use crate::storage::NovelStorage;
use reqwest::Client;
use scraper::{Html, Selector};
use sqlx::sqlite::SqlitePool;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;

/// 判斷兩個 URL 是否同源
fn same_origin(a: &str, b: &str) -> bool {
    match (reqwest::Url::parse(a), reqwest::Url::parse(b)) {
        (Ok(a), Ok(b)) => a.origin() == b.origin(),
        _ => false,
    }
}

/// 章節資訊（從來源網站章節列表解析）
#[derive(Debug, Clone)]
pub struct ChapterInfo {
    pub chapter_num: i32,
    pub chapter_title: String,
    pub url: String,
}

/// 批次爬取協調器
pub struct BatchCrawler {
    pub manager: Arc<CrawlerManager>,
    pub db: SqlitePool,
    pub localizer: Arc<TwLocalizer>,
    pub storage: Arc<NovelStorage>,
    pub client: Client,
}

impl BatchCrawler {
    pub fn new(
        manager: Arc<CrawlerManager>,
        db: SqlitePool,
        localizer: Arc<TwLocalizer>,
        storage: Arc<NovelStorage>,
    ) -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36",
            )
            .build()
            .expect("Failed to build reqwest client for BatchCrawler");

        Self {
            manager,
            db,
            localizer,
            storage,
            client,
        }
    }

    /// 爬取指定書籍的章節範圍
    ///
    /// 邏輯：
    /// 1. 讀取 crawl_books 配置與來源網站設定
    /// 2. 從來源站抓取章節列表（依 list_selector 解析）
    /// 3. 依 start_chapter_title / end_chapter_title 過濾範圍
    /// 4. 從 last_crawled_chapter_num + 1 開始依序爬取
    /// 5. 每章寫入 .dat + 更新 SQLite + 記錄 crawl_logs
    pub async fn crawl_book_range(
        &self,
        crawl_book_id: i32,
        max_chapters: Option<u32>,
    ) -> Result<usize, Box<dyn std::error::Error + Send + Sync>> {
        // 1. 讀取配置
        let crawl_book = get_crawl_book_by_id(&self.db, crawl_book_id)
            .await?
            .ok_or("crawl book not found")?;
        let source = get_crawl_source_by_id(&self.db, crawl_book.source_id)
            .await?
            .ok_or("source not found")?;
        let _book = crate::db::repository::get_book_by_id(&self.db, crawl_book.book_id)
            .await?
            .ok_or("book not found")?;

        // 2. 從來源站抓取章節列表
        let chapters = self.fetch_chapter_list(&source, &crawl_book).await?;

        // 3. 依 start/end_chapter_title 過濾
        let filtered = self.filter_by_title_range(&chapters, &crawl_book)?;

        // 4. 只取 last_crawled_chapter_num 之後的新章
        //    以章節序號過濾（不可用 skip，章節序號取自標題「第N章」，
        //    與清單位置可能不一致，例如來源清單插入修訂章）
        let last_num = crawl_book.last_crawled_chapter_num;
        let to_crawl: Vec<ChapterInfo> = filtered
            .into_iter()
            .filter(|c| c.chapter_num > last_num)
            .take(max_chapters.unwrap_or(u32::MAX) as usize)
            .collect();

        if to_crawl.is_empty() {
            log::info!(
                "[BatchCrawler] crawl_book_id={} 無新章節需爬取（last={}）",
                crawl_book_id,
                crawl_book.last_crawled_chapter_num
            );
            return Ok(0);
        }

        log::info!(
            "[BatchCrawler] crawl_book_id={} 準備爬取 {} 章，從第 {} 章開始",
            crawl_book_id,
            to_crawl.len(),
            to_crawl.first().map(|c| c.chapter_num).unwrap_or(0)
        );

        // 5. 依序爬取（一次 session 多章，章節間 30–120 秒）
        let list_referer = crawl_book
            .source_book_url
            .clone()
            .unwrap_or_else(|| source.base_url.clone());
        let mut previous_referer = crawl_book.last_crawled_chapter_url.clone();
        let referer_mode = source.referer_mode.as_str();

        let min_delay_secs = std::env::var("CRAWLER_CHAPTER_DELAY_MIN_SECS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(30);
        let max_delay_secs = std::env::var("CRAWLER_CHAPTER_DELAY_MAX_SECS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(120)
            .max(min_delay_secs);

        let mut success_count = 0usize;
        // 依該書設定決定是否清洗與是否簡繁轉換
        let options = CrawlTextOptions {
            clean_enabled: crawl_book.clean_enabled,
            clean_regex: crawl_book.clean_regex.clone(),
            convert_enabled: crawl_book.convert_enabled,
        };
        for (index, chap) in to_crawl.iter().enumerate() {
            let referer = if referer_mode == "none" {
                None
            } else {
                let candidate = match referer_mode {
                    "previous" => previous_referer
                        .clone()
                        .or_else(|| Some(list_referer.clone())),
                    "auto" => {
                        if index == 0 && previous_referer.is_none() {
                            Some(list_referer.clone())
                        } else {
                            previous_referer
                                .clone()
                                .or_else(|| Some(list_referer.clone()))
                        }
                    }
                    _ => Some(list_referer.clone()),
                };

                // 只送 same-origin Referer，否則退回章節列表
                candidate
                    .filter(|value| same_origin(value, &chap.url))
                    .or_else(|| {
                        if same_origin(&list_referer, &chap.url) {
                            Some(list_referer.clone())
                        } else {
                            None
                        }
                    })
            };

            let task = crate::crawler::CrawlTask {
                book_id: crawl_book.book_id as u64,
                chapter_index: chap.chapter_num as u32,
                target_url: chap.url.clone(),
                content_selector: source.content_selector.clone(),
                crawl_book_id: Some(crawl_book_id),
                use_sidecar: source.use_sidecar,
                referer,
                task_type: "chapter".to_string(),
                list_selector: None,
                list_url: Some(list_referer.clone()),
                title_selector: None,
                chapter_title: Some(chap.chapter_title.clone()),
                overwrite: false,
                start_chapter_num: None,
            };

            match self
                .process_single(&task, &chap.chapter_title, crawl_book_id, &options)
                .await
            {
                Ok(stored) => {
                    // 已有正文（stored=false）也視為已處理，推進進度避免下次重複檢查
                    update_crawl_progress(
                        &self.db,
                        crawl_book_id,
                        chap.chapter_num,
                        Some(&chap.url),
                    )
                    .await?;
                    let log_status = if stored { "success" } else { "skipped" };
                    create_crawl_log(
                        &self.db,
                        crawl_book_id,
                        chap.chapter_num,
                        Some(&chap.chapter_title),
                        log_status,
                        None,
                    )
                    .await?;
                    if stored {
                        success_count += 1;
                        log::info!(
                            "[BatchCrawler] 完成 crawl_book_id={} chapter={} title={}",
                            crawl_book_id,
                            chap.chapter_num,
                            chap.chapter_title
                        );
                    } else {
                        log::info!(
                            "[BatchCrawler] 跳過已有正文 crawl_book_id={} chapter={} title={}",
                            crawl_book_id,
                            chap.chapter_num,
                            chap.chapter_title
                        );
                    }
                }
                Err(e) => {
                    create_crawl_log(
                        &self.db,
                        crawl_book_id,
                        chap.chapter_num,
                        Some(&chap.chapter_title),
                        "failed",
                        Some(&e.to_string()),
                    )
                    .await?;
                    log::warn!(
                        "[BatchCrawler] 失敗 crawl_book_id={} chapter={} title={} err={}",
                        crawl_book_id,
                        chap.chapter_num,
                        chap.chapter_title,
                        e
                    );
                }
            }

            // 下一章的 Referer 使用本章 URL（模擬「下一章」點擊）
            previous_referer = Some(chap.url.clone());

            // 章節間隨機延遲（預設 30–120 秒；最後一章不等待）
            if index + 1 < to_crawl.len() {
                let delay_ms = if max_delay_secs == min_delay_secs {
                    min_delay_secs * 1000
                } else {
                    rand::random::<u64>()
                        % ((max_delay_secs - min_delay_secs) * 1000 + 1)
                        + min_delay_secs * 1000
                };
                sleep(Duration::from_millis(delay_ms)).await;
            }
        }

        Ok(success_count)
    }

    /// 排程器用：以現有兩階段流程提交本書的章節列表任務。
    ///
    /// 與手動爬取相同，list 任務會自動建立缺少的 `chapters` 記錄，
    /// 再衍生章節任務；避免 BatchCrawler 直接更新不存在的章節。
    pub async fn submit_book_session(
        &self,
        crawl_book_id: i32,
    ) -> Result<i32, Box<dyn std::error::Error + Send + Sync>> {
        let crawl_book = get_crawl_book_by_id(&self.db, crawl_book_id)
            .await?
            .ok_or("crawl book not found")?;
        let source = get_crawl_source_by_id(&self.db, crawl_book.source_id)
            .await?
            .ok_or("source not found")?;

        let list_url = crawl_book
            .source_book_url
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or("此爬取配置未設定來源書籍網址")?
            .to_string();

        let list_selector = source
            .list_selector
            .as_deref()
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .ok_or("此來源未設定章節列表選擇器")?
            .to_string();

        let task_id = self
            .manager
            .submit_list_task(
                crawl_book.book_id as u64,
                Some(crawl_book_id),
                list_url,
                list_selector,
                source.content_selector.clone(),
                source.title_selector.clone(),
                source.use_sidecar,
                false, // 排程器不覆寫既有正文
                None,  // 由 ListFilter 依 last_crawled 進度過濾
            )
            .await?;
        Ok(task_id)
    }

    /// 處理單章：抓取 → 清洗本地化 → 寫入 .dat → 更新 chapters 表
    ///
    /// 回傳 `Ok(false)` 表示章節已有正文而跳過（不重新抓取、不覆寫）。
    async fn process_single(
        &self,
        task: &crate::crawler::CrawlTask,
        chapter_title: &str,
        _crawl_book_id: i32,
        options: &CrawlTextOptions,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        // 0. 防覆寫：先確認章節是否已有正文，避免重新抓取後蓋掉既有內容
        let existing: Option<(i32, i64)> = sqlx::query_as(
            "SELECT id, content_length FROM chapters WHERE book_id = ?1 AND chapter_num = ?2",
        )
        .bind(task.book_id as i32)
        .bind(task.chapter_index as i32)
        .fetch_optional(&self.db)
        .await?;
        let Some((_, content_length)) = existing else {
            return Err(format!(
                "chapter record not found: book_id={} chapter_index={}",
                task.book_id, task.chapter_index
            )
            .into());
        };
        if content_length > 0 && !task.overwrite {
            log::info!(
                "[BatchCrawler] 章節已有正文，跳過 book_id={} chapter={} title={}",
                task.book_id,
                task.chapter_index,
                chapter_title
            );
            return Ok(false);
        }

        // 1. Fast Path 優先，失敗時自動升級 Sidecar（與單筆任務一致）
        let fetched = fetch_html_with_fallback(
            &task.target_url,
            &task.content_selector,
            &self.client,
            task.use_sidecar,
            task.referer.as_deref(),
            ValidateMode::Content,
        )
        .await?;

        // 2. 清洗 + 本地化（依 CrawlTextOptions 決定是否清洗與是否轉簡→繁）
        let clean_content =
            extract_clean_and_localize(&fetched.html, &task.content_selector, &self.localizer, Some(options))?;

        // 章節標題亦依設定清洗與轉換（不加段落縮進）
        let clean_title = transform_title(chapter_title, options, &self.localizer)?;

        // 3. 寫入 zstd 壓縮儲存（內容 hash 去重）
        let outcome = self.storage.append_chapter_dedup(&clean_content).await?;
        let (offset, length) = (outcome.offset, outcome.length);
        let word_count = clean_content.chars().count() as i64;
        let adult_stats = crate::content_auditor::analyze(&clean_content);

        // 4. 更新 SQLite chapters 表
        let affected = sqlx::query(
            "UPDATE chapters SET content_offset = ?1, content_length = ?2, word_count = ?3,
             adult_ratio = ?7, effective_char_count = ?8, adult_effective_char_count = ?9,
             chapter_title = COALESCE(?6, chapter_title) WHERE book_id = ?4 AND chapter_num = ?5",
        )
        .bind(offset)
        .bind(length)
        .bind(word_count)
        .bind(task.book_id as i32)
        .bind(task.chapter_index as i32)
        .bind(clean_title.as_str())
        .bind(adult_stats.adult_ratio)
        .bind(adult_stats.effective_char_count)
        .bind(adult_stats.adult_effective_char_count)
        .execute(&self.db)
        .await?
        .rows_affected();
        if affected == 0 {
            return Err(format!(
                "chapter record disappeared during crawl: book_id={} chapter_index={}",
                task.book_id, task.chapter_index
            )
            .into());
        }

        recalc_book_word_count(&self.db, task.book_id as i32).await?;
        touch_book_updated_at(&self.db, task.book_id as i32).await?;

        log::debug!(
            "[BatchCrawler] chapter={} word_count={} offset={} length={} deduped={}",
            chapter_title,
            word_count,
            offset,
            length,
            outcome.deduped
        );

        Ok(true)
    }

    /// 從來源網站抓取章節列表
    async fn fetch_chapter_list(
        &self,
        source: &CrawlSource,
        crawl_book: &CrawlBook,
    ) -> Result<Vec<ChapterInfo>, Box<dyn std::error::Error + Send + Sync>> {
        let list_url = crawl_book
            .source_book_url
            .as_deref()
            .unwrap_or(&source.base_url);

        let list_selector = source.list_selector.clone().unwrap_or_default();
        let fetched = fetch_html_with_fallback(
            list_url,
            &list_selector,
            &self.client,
            source.use_sidecar,
            None,
            ValidateMode::List,
        )
        .await?;

        let document = Html::parse_document(&fetched.html);
        let selector = Selector::parse(&source.list_selector.clone().unwrap_or_default())
            .map_err(|e| format!("無效的章節列表選擇器: {e}"))?;

        // 先收集所有章節（URL + 標題），再統一指派章節序號
        let mut entries: Vec<(String, Option<String>)> = Vec::new();
        let mut count = 0;

        for element in document.select(&selector) {
            let title = element.text().collect::<String>().trim().to_string();
            if title.is_empty() {
                continue;
            }

            // 嘗試從 href 中提取章節 ID（取 URL 路徑最後一段，去掉副檔名）
            let chapter_id = element
                .value()
                .attr("href")
                .and_then(|href| {
                    href.split('/').last().and_then(|seg| {
                        let seg = seg.split('.').next().unwrap_or(seg);
                        if seg.is_empty() {
                            None
                        } else {
                            Some(seg.to_string())
                        }
                    })
                })
                .unwrap_or_else(|| count.to_string());

            // 若設定 chapter_url_pattern，使用模板構建章節 URL（支援 {書籍id}、{章節id}、{book_id}、{chapter_id}）
            let full_url = if let Some(pattern) = &source.chapter_url_pattern {
                let url = pattern
                    .replace("{書籍id}", &crawl_book.source_book_id)
                    .replace("{章節id}", &chapter_id)
                    .replace("{book_id}", &crawl_book.source_book_id)
                    .replace("{chapter_id}", &chapter_id);
                if url.starts_with("http") {
                    url
                } else {
                    format!("{}{}", source.base_url.trim_end_matches('/'), url)
                }
            } else {
                // 沒有模板時，保持原有邏輯：從 href 提取或 fallback
                let url = element
                    .value()
                    .attr("href")
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| format!("{}/chapter/{}", source.base_url, count + 1));
                if url.starts_with("http") {
                    url
                } else {
                    format!("{}{}", source.base_url.trim_end_matches('/'), url)
                }
            };

            count += 1;
            entries.push((full_url, Some(title)));
        }

        // 章節序號取自標題中的「第N章」，避免來源清單插入修訂章造成整體錯位
        let chapter_nums = assign_chapter_numbers(&entries);

        let mut chapters = Vec::new();
        for (index, (url, title)) in entries.into_iter().enumerate() {
            let Some(chapter_num) = chapter_nums[index] else {
                continue;
            };
            chapters.push(ChapterInfo {
                chapter_num: chapter_num as i32,
                chapter_title: title.unwrap_or_default(),
                url,
            });
        }

        if chapters.is_empty() {
            return Err("來源網站未解析到任何章節".into());
        }

        Ok(chapters)
    }

    /// 依 start_chapter_title / end_chapter_title 過濾章節範圍
    fn filter_by_title_range(
        &self,
        chapters: &[ChapterInfo],
        crawl_book: &CrawlBook,
    ) -> Result<Vec<ChapterInfo>, Box<dyn std::error::Error + Send + Sync>> {
        let start_title = crawl_book.start_chapter_title.as_deref();
        let end_title = crawl_book.end_chapter_title.as_deref();

        let start_idx = if let Some(t) = start_title {
            chapters
                .iter()
                .position(|c| c.chapter_title.contains(t))
                .ok_or_else(|| format!("找不到開始章節標題: {t}"))?
        } else {
            0
        };

        let end_idx = if let Some(t) = end_title {
            chapters
                .iter()
                .position(|c| c.chapter_title.contains(t))
                .ok_or_else(|| format!("找不到結束章節標題: {t}"))?
        } else {
            chapters.len() - 1
        };

        if start_idx > end_idx {
            return Err("開始章節標題在結束章節標題之後".into());
        }

        Ok(chapters[start_idx..=end_idx].to_vec())
    }
}
