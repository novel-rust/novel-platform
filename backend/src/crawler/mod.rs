//! 後台背景爬蟲 Worker（Actix-web 相容，tokio::spawn 獨立背景迴圈）
//!
//! 熱路徑零效能損耗：爬蟲與 Actix 前台 API 執行緒完全隔離。
//! 任務生命週期同步寫入 `crawl_tasks`，供後台列表追蹤排隊/執行/完成/失敗。

pub mod batch;
pub mod fetcher;
pub mod locale;
pub mod sanitizer;
pub mod scheduler;
pub mod sidecar;

use crate::crawler::fetcher::{fetch_html_with_fallback, ValidateMode};
use crate::crawler::locale::TwLocalizer;
use crate::crawler::sanitizer::{
    extract_clean_and_localize, CrawlTextOptions, transform_title,
};
use crate::db::repository::{
    create_chapter_with_visibility, create_crawl_log, create_crawl_task,
    get_crawl_book_by_id, mark_crawl_task_finished, mark_crawl_task_running,
    recalc_book_word_count, touch_book_updated_at, update_crawl_book_last_chapter,
};
use crate::storage::NovelStorage;
use scraper::{Html, Selector};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqlitePool;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tokio::sync::{mpsc, Semaphore};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrawlTask {
    pub book_id: u64,
    /// 章節索引（僅對 chapter 任務有效）
    pub chapter_index: u32,
    pub target_url: String,
    /// 正文 CSS 選擇器（僅對 chapter 任務有效）
    pub content_selector: String,
    /// 對應 `crawl_books.id`；有值時，任務完成/失敗會寫入 crawl_logs。
    #[serde(default)]
    pub crawl_book_id: Option<i32>,
    /// 是否改走外部 Sidecar 渲染通道（已知反爬網站）
    #[serde(default)]
    pub use_sidecar: bool,
    /// 本次抓取使用的 Referer（None = 不送）
    #[serde(default)]
    pub referer: Option<String>,
    /// 任務類型："list"（章節列表抓取）或 "chapter"（單章內容抓取）
    #[serde(default = "default_task_type")]
    pub task_type: String,
    /// 章節列表 CSS 選擇器（僅對 list 任務有效，如 ".mulu_list li a"）
    #[serde(default)]
    pub list_selector: Option<String>,
    /// 章節列表 URL（僅對 chapter 任務有效，指向所屬列表頁）
    #[serde(default)]
    pub list_url: Option<String>,
    /// 章節標題 CSS 選擇器（僅對 chapter 任務有效，如 "h1.title"）
    /// 有值時於抓取章節內容頁時一併擷取標題並回寫 chapters.chapter_title。
    #[serde(default)]
    pub title_selector: Option<String>,
    /// 章節標題（由章節列表頁解析而來，寫入 chapters.chapter_title）
    #[serde(default)]
    pub chapter_title: Option<String>,
    /// 是否允許覆寫已有正文的章節（預設 false：跳過既有內容，避免蓋掉人工編輯）
    #[serde(default)]
    pub overwrite: bool,
    /// 指定從第幾章開始爬取（僅對 list 任務有效；None = 依 crawl_books 設定）
    #[serde(default)]
    pub start_chapter_num: Option<u32>,
}

fn default_task_type() -> String {
    "chapter".to_string()
}

/// 章節列表階段的過濾條件（來自 `crawl_books` 設定）。
///
/// 兩階段爬取若不套用這些條件，會把清單中所有章節都重爬一次並覆寫既有內容，
/// 因此 list 任務必須以本結構過濾後才建立 chapter 任務。
#[derive(Debug, Default, Clone)]
pub struct ListFilter {
    /// 開始章節標題（包含比對）；None = 從清單第一筆開始
    pub start_chapter_title: Option<String>,
    /// 結束章節標題（包含比對）；None = 到清單最後一筆
    pub end_chapter_title: Option<String>,
    /// 只建立章節號大於此值的任務（續爬）；None = 不限制
    pub after_chapter_num: Option<u32>,
}

impl ListFilter {
    /// 依 `crawl_books` 設定建立過濾條件。
    ///
    /// `crawl_book` 不存在（例如已被刪除）時回傳空的過濾條件，
    /// 行為與 `/api/admin/crawl/list` 不帶 `crawl_book_id` 時一致。
    pub fn from_crawl_book(crawl_book: Option<&crate::db::models::CrawlBook>) -> Self {
        let Some(cb) = crawl_book else {
            return Self::default();
        };

        let non_empty = |value: &Option<String>| -> Option<String> {
            value
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        };

        Self {
            start_chapter_title: non_empty(&cb.start_chapter_title),
            end_chapter_title: non_empty(&cb.end_chapter_title),
            // last_crawled_chapter_num < 0 代表尚未爬取，視為 0
            after_chapter_num: Some(cb.last_crawled_chapter_num.max(0) as u32),
        }
    }
}

/// 計算實際的續爬起點（只建立大於此章節號的任務）。
///
/// - `progress`：`crawl_books.last_crawled_chapter_num`
/// - `explicit_start`：使用者指定的起始章節（含）
/// - `overwrite`：true 時忽略既有進度，只受指定起始章節限制
pub fn resolve_after_chapter_num(
    progress: Option<u32>,
    explicit_start: Option<u32>,
    overwrite: bool,
) -> Option<u32> {
    let explicit_after = explicit_start.filter(|num| *num > 0).map(|num| num - 1);

    if overwrite {
        return explicit_after;
    }

    match (progress, explicit_after) {
        (Some(progress), Some(start)) => Some(progress.max(start)),
        (progress, start) => progress.or(start),
    }
}

/// 套用章節範圍與續爬進度過濾，回傳要建立的章節任務 `(章節號, URL, 標題)`。
///
/// 純函數：不碰 HTML / DB，方便單元測試。
pub fn plan_chapter_tasks(
    entries: &[(String, Option<String>)],
    filter: &ListFilter,
) -> Result<Vec<(u32, String, Option<String>)>, Box<dyn std::error::Error + Send + Sync>> {
    let find_title_index = |wanted: &str| -> Option<usize> {
        entries
            .iter()
            .position(|(_, title)| title.as_deref().is_some_and(|t| t.contains(wanted)))
    };

    let start_idx = match filter.start_chapter_title.as_deref() {
        Some(title) => {
            find_title_index(title).ok_or_else(|| format!("找不到開始章節標題: {title}"))?
        }
        None => 0,
    };

    let end_idx = match filter.end_chapter_title.as_deref() {
        Some(title) => {
            find_title_index(title).ok_or_else(|| format!("找不到結束章節標題: {title}"))?
        }
        None => entries.len().saturating_sub(1),
    };

    if start_idx > end_idx {
        return Err("開始章節標題在結束章節標題之後".into());
    }

    // 先裁切範圍再指派序號：序號取自標題「第N章」，不受清單位置影響
    let ranged = &entries[start_idx..=end_idx];
    let numbers = assign_chapter_numbers(ranged);

    let mut planned = Vec::new();
    for (index, (href, title)) in ranged.iter().enumerate() {
        let Some(chapter_num) = numbers[index] else {
            continue;
        };
        if let Some(after) = filter.after_chapter_num {
            if chapter_num <= after {
                continue;
            }
        }
        planned.push((chapter_num, href.clone(), title.clone()));
    }

    Ok(planned)
}

/// 為章節列表的每一筆指派本地章節序號。
///
/// - 優先採用標題中的「第N章」編號（阿拉伯或中文數字皆可）。
/// - 編號重複時（例如修訂章「第69章（修）」與原章「第69章」並存），
///   保留先出現者，後者跳過，避免兩個任務互相覆寫同一筆記錄。
/// - 沒有可解析編號者，依清單順序填補尚未使用的序號。
/// 判斷是否為卷名（例如「第一卷」），避免被當成無編號章節補號。
fn looks_like_volume_title(title: &str) -> bool {
    let title = title.trim();
    title.starts_with('第') && title.contains('卷') && !title.contains('章')
}

pub fn assign_chapter_numbers(entries: &[(String, Option<String>)]) -> Vec<Option<u32>> {
        use std::collections::HashSet;

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        enum Slot {
            /// 標題沒有可解析的章節編號 → 依清單順序補號
            Unnumbered,
            /// 編號與前面重複（修訂章）→ 略過，避免覆寫既有章節
            Duplicate,
            /// 已指派章節序號
            Assigned(u32),
            /// 卷名／非章節項目 → 不建立章節
            Skip,
        }

        let mut slots: Vec<Slot> = vec![Slot::Unnumbered; entries.len()];
        let mut used: HashSet<u32> = HashSet::new();

        for (index, (_, title)) in entries.iter().enumerate() {
            if title.as_deref().is_some_and(looks_like_volume_title) {
                slots[index] = Slot::Skip;
                continue;
            }
            let Some(number) = title.as_deref().and_then(parse_chapter_number) else {
                continue;
            };
            if number == 0 {
                continue;
            }
            if used.insert(number) {
                slots[index] = Slot::Assigned(number);
            } else {
                slots[index] = Slot::Duplicate;
                log::warn!(
                    "[Crawler] 章節編號 {number} 重複（{title:?}），略過此筆以免覆寫既有章節"
                );
            }
        }

        // 沒有編號者依清單順序補上尚未使用的序號
        let mut next = 1u32;
        for slot in slots.iter_mut() {
            if *slot != Slot::Unnumbered {
                continue;
            }
            while used.contains(&next) {
                next += 1;
            }
            *slot = Slot::Assigned(next);
            used.insert(next);
            next += 1;
        }

        slots
            .into_iter()
            .map(|slot| match slot {
                Slot::Assigned(number) => Some(number),
                Slot::Unnumbered | Slot::Duplicate | Slot::Skip => None,
            })
            .collect()
}

/// 從章節標題解析章節編號，支援「第12章」與「第十二章」。
pub fn parse_chapter_number(title: &str) -> Option<u32> {
        let chars: Vec<char> = title.chars().collect();
        let mut index = 0usize;

        while index < chars.len() {
            if chars[index] != '第' {
                index += 1;
                continue;
            }

            let mut cursor = index + 1;
            while cursor < chars.len() && chars[cursor] != '章' && chars[cursor] != '第' {
                cursor += 1;
            }
            if cursor < chars.len() && chars[cursor] == '章' {
                let digits: String = chars[index + 1..cursor].iter().collect();
                if let Some(number) = parse_numeral(&digits) {
                    return Some(number);
                }
            }
            index += 1;
        }

        None
}

/// 解析阿拉伯數字或中文數字（十 / 百）。
fn parse_numeral(digits: &str) -> Option<u32> {
        let digits = digits.trim();
        if digits.is_empty() || digits.chars().count() > 12 {
            return None;
        }

        if digits.chars().all(|c| c.is_ascii_digit()) {
            return digits.parse::<u32>().ok();
        }

        let mut result = 0u32;
        let mut current = 0u32;
        let mut seen = false;

        for ch in digits.chars() {
            match ch {
                '零' => current = 0,
                '一' => current = 1,
                '二' | '兩' => current = 2,
                '三' => current = 3,
                '四' => current = 4,
                '五' => current = 5,
                '六' => current = 6,
                '七' => current = 7,
                '八' => current = 8,
                '九' => current = 9,
                '十' => {
                    result += if current == 0 { 10 } else { current * 10 };
                    current = 0;
                    seen = true;
                }
                '百' => {
                    result += if current == 0 { 100 } else { current * 100 };
                    current = 0;
                    seen = true;
                }
                '千' => {
                    result += if current == 0 { 1_000 } else { current * 1_000 };
                    current = 0;
                    seen = true;
                }
                '萬' => {
                    result += if current == 0 { 10_000 } else { current * 10_000 };
                    current = 0;
                    seen = true;
                }
                _ => return None,
            }
            if ch != '零' {
                seen = true;
            }
        }

        if !seen {
            return None;
        }
        Some(result + current)
}

/// 佇列中的任務：`id` 對應 `crawl_tasks.id`。
pub struct QueuedTask {
    pub id: i32,
    pub task: CrawlTask,
}

/// 爬取並發數預設值（後台可調整並持久化於 settings）。
pub const DEFAULT_CRAWLER_CONCURRENCY: usize = 8;
pub const MIN_CRAWLER_CONCURRENCY: usize = 1;
pub const MAX_CRAWLER_CONCURRENCY: usize = 32;
pub const CRAWLER_CONCURRENCY_KEY: &str = "crawler_concurrency";

#[derive(Clone)]
pub struct CrawlerManager {
    task_tx: mpsc::Sender<QueuedTask>,
    pub concurrency_limit: Arc<Semaphore>,
    current_concurrency: Arc<AtomicUsize>,
    pub localizer: Arc<TwLocalizer>,
    pub storage: Arc<NovelStorage>,
    pub db: SqlitePool,
}

impl CrawlerManager {
    pub fn new(
        max_concurrent: usize,
        localizer: Arc<TwLocalizer>,
        storage: Arc<NovelStorage>,
        db: SqlitePool,
    ) -> Self {
        let (task_tx, mut task_rx) = mpsc::channel::<QueuedTask>(10_000);
        let max_concurrent = max_concurrent.clamp(
            MIN_CRAWLER_CONCURRENCY,
            MAX_CRAWLER_CONCURRENCY,
        );
        let concurrency_limit = Arc::new(Semaphore::new(max_concurrent));
        let current_concurrency = Arc::new(AtomicUsize::new(max_concurrent));
        let sem_clone = concurrency_limit.clone();
        let localizer_clone = localizer.clone();
        let storage_clone = storage.clone();
        let db_clone = db.clone();

        let direct_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/128.0.0.0 Safari/537.36",
            )
            .build()
            .expect("Failed to build reqwest client");

        // 啟動背景調度主迴圈（獨立於 Actix HTTP 執行緒）
        let task_tx_clone = task_tx.clone();
        tokio::spawn(async move {
            while let Some(queued) = task_rx.recv().await {
                let permit = sem_clone.clone().acquire_owned().await.unwrap();
                let client = direct_client.clone();
                let loc = localizer_clone.clone();
                let storage = storage_clone.clone();
                let db = db_clone.clone();
                let task_tx = task_tx_clone.clone();

                let QueuedTask { id, task } = queued;

                tokio::spawn(async move {
                    // 隨機抖動 Jitter：Fast Path 1.5~4s；Sidecar 3~8s（配合 Sidecar 併發上限）
                    let jitter_ms = if task.use_sidecar {
                        rand::random::<u64>() % 5000 + 3000
                    } else {
                        rand::random::<u64>() % 2500 + 1500
                    };
                    tokio::time::sleep(std::time::Duration::from_millis(jitter_ms)).await;

                    if let Err(e) = Self::process_single_task(id, task, &client, &loc, &storage, &db, &task_tx).await
                    {
                        eprintln!("[Crawler Error] {e}");
                    }
                    drop(permit);
                });
            }
        });

        Self {
            task_tx,
            concurrency_limit,
            current_concurrency,
            localizer,
            storage,
            db,
        }
    }

    /// 目前設定的爬取並發上限。
    pub fn concurrency(&self) -> usize {
        self.current_concurrency.load(Ordering::SeqCst)
    }

    /// 動態調整爬取並發上限（增加立即生效；減少會在現有任務釋放 permit 後生效）。
    pub fn set_concurrency(&self, new_limit: usize) {
        let new_limit =
            new_limit.clamp(MIN_CRAWLER_CONCURRENCY, MAX_CRAWLER_CONCURRENCY);
        let old_limit = self.current_concurrency.swap(new_limit, Ordering::SeqCst);

        if new_limit > old_limit {
            self.concurrency_limit.add_permits(new_limit - old_limit);
        } else if new_limit < old_limit {
            let excess = old_limit - new_limit;
            let semaphore = self.concurrency_limit.clone();
            // 背景收回多餘 permit，避免阻塞 API；收回前仍可能有較多任務並行。
            tokio::spawn(async move {
                if let Ok(permits) = semaphore.acquire_many_owned(excess as u32).await {
                    permits.forget();
                }
            });
        }
    }

    /// 提交爬蟲任務（由 async API handler 呼叫），回傳 `crawl_tasks.id`。
    ///
    /// 使用非阻塞的 `send().await`；切勿在 Actix/Tokio runtime 執行緒內使用
    /// `blocking_send`，否則會 panic（Cannot block the current thread from within a runtime）。
    pub async fn submit(&self, task: CrawlTask) -> Result<i32, String> {
        let task_id = create_crawl_task(&self.db, &task)
            .await
            .map_err(|e| format!("建立爬蟲任務失敗: {e}"))?;

        if let Err(err) = self.task_tx.send(QueuedTask { id: task_id, task }).await {
            let _ = mark_crawl_task_finished(
                &self.db,
                task_id,
                "failed",
                false,
                Some("任務佇列已關閉"),
            )
            .await;
            return Err(format!("爬蟲佇列已關閉: {err}"));
        }

        Ok(task_id)
    }

    /// 將既有任務重新送入 worker 佇列（不新增 `crawl_tasks` 記錄）。
    pub async fn requeue(&self, task_id: i32, task: CrawlTask) -> Result<(), String> {
        self.task_tx
            .send(QueuedTask {
                id: task_id,
                task,
            })
            .await
            .map_err(|e| format!("重新排入爬蟲佇列失敗: {e}"))
    }

    /// 提交章節列表爬取任務（由 async API handler 呼叫）。
    ///
    /// 會先建立一個 list 任務，Worker 抓取章節列表後，
    /// 會為每個章節自動建立 chapter 任務。
    ///
    /// `crawl_book_id` 對應 `crawl_books.id`（None = 不寫入 crawl_logs）。
    /// `overwrite` = true 時允許以來源內容覆寫已有正文的章節。
    /// `start_chapter_num` 可明確指定起始章節（覆寫 crawl_books 的續爬進度）。
    #[allow(clippy::too_many_arguments)]
    pub async fn submit_list_task(
        &self,
        book_id: u64,
        crawl_book_id: Option<i32>,
        list_url: String,
        list_selector: String,
        content_selector: String,
        title_selector: Option<String>,
        use_sidecar: bool,
        overwrite: bool,
        start_chapter_num: Option<u32>,
    ) -> Result<i32, String> {
        let task = CrawlTask {
            book_id,
            chapter_index: 0,
            target_url: list_url.clone(),
            content_selector: content_selector.clone(),
            crawl_book_id,
            use_sidecar,
            referer: None,
            task_type: "list".to_string(),
            list_selector: Some(list_selector),
            list_url: Some(list_url),
            title_selector,
            chapter_title: None,
            overwrite,
            start_chapter_num,
        };

        let task_id = create_crawl_task(&self.db, &task)
            .await
            .map_err(|e| format!("建立爬蟲任務失敗: {e}"))?;

        if let Err(err) = self.task_tx.send(QueuedTask { id: task_id, task }).await {
            let _ = mark_crawl_task_finished(
                &self.db,
                task_id,
                "failed",
                false,
                Some("任務佇列已關閉"),
            )
            .await;
            return Err(format!("爬蟲佇列已關閉: {err}"));
        }

        Ok(task_id)
    }

    async fn process_single_task(
        task_id: i32,
        task: CrawlTask,
        client: &reqwest::Client,
        localizer: &TwLocalizer,
        storage: &NovelStorage,
        db: &SqlitePool,
        task_tx: &mpsc::Sender<QueuedTask>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if let Err(e) = mark_crawl_task_running(db, task_id).await {
            eprintln!("[Crawler] 更新任務狀態失敗 id={task_id}: {e}");
        }

        // 根據任務類型分派處理
        match task.task_type.as_str() {
            "list" => {
                // 階段一：抓取章節列表頁
                // 刻意分成「async 抓 HTML → 同步解析 → async 提交」三段，
                // 因為 scraper::Html 不是 Send，不能跨越 await 邊界。
                let fetched = fetch_html_with_fallback(
                    &task.target_url,
                    task.list_selector.as_deref().unwrap_or("#content"),
                    client,
                    task.use_sidecar,
                    task.referer.as_deref(),
                    ValidateMode::List,
                )
                .await
                .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> {
                    eprintln!("[Crawler] 章節列表抓取失敗 {}: {e}", task.target_url);
                    e.into()
                })?;

                // 階段二：同步解析章節列表 → 產生 chapter 任務
                // 套用 crawl_books 的開始/結束章節與續爬進度，避免手動爬取時全量重爬
                let mut filter = match task.crawl_book_id {
                    Some(crawl_book_id) => match get_crawl_book_by_id(db, crawl_book_id).await {
                        Ok(crawl_book) => ListFilter::from_crawl_book(crawl_book.as_ref()),
                        Err(e) => {
                            return Err(format!(
                                "讀取爬取配置失敗 crawl_book_id={crawl_book_id}: {e}"
                            )
                            .into())
                        }
                    },
                    None => ListFilter::default(),
                };

                // 明確指定起始章節（API/UI 的「從第 N 章開始」）
                // - 有指定數字時，忽略設定中的開始章節標題（數字優先）
                // - 覆寫模式：忽略既有爬取進度，只受明確起始章節限制
                // - 一般模式：取「既有進度」與「指定起始章節」中較後者，避免重爬
                if task.start_chapter_num.is_some() {
                    filter.start_chapter_title = None;
                }
                filter.after_chapter_num = resolve_after_chapter_num(
                    filter.after_chapter_num,
                    task.start_chapter_num,
                    task.overwrite,
                );

                let chapter_tasks = Self::process_list_task_sync(&task, &fetched.html, &filter)?;

                // 階段三：確保章節記錄存在 → 建立任務 → 投遞到工作佇列
                let mut created_count = 0usize;
                let mut skipped_count = 0usize;

                // 依該書設定決定是否清洗與是否簡繁轉換（標題於入庫時先行轉換）
                let options = Self::crawl_text_options_for(db, task.crawl_book_id).await?;

                for chapter_task in chapter_tasks {
                    let chapter_num = chapter_task.chapter_index as i32;
                    let raw_title = chapter_task
                        .chapter_title
                        .clone()
                        .unwrap_or_else(|| format!("第 {chapter_num} 章"));
                    let title = transform_title(&raw_title, &options, localizer)?;

                    // 已有正文的章節預設跳過，避免覆寫人工編輯內容；
                    // 僅在 overwrite=true 時允許重新抓取覆寫。
                    let existing: Option<(i32, i64)> = sqlx::query_as(
                        "SELECT id, content_length FROM chapters WHERE book_id = ?1 AND chapter_num = ?2",
                    )
                    .bind(task.book_id as i32)
                    .bind(chapter_num)
                    .fetch_optional(db)
                    .await?;

                    match existing {
                        Some((_, content_length)) if content_length > 0 && !task.overwrite => {
                            skipped_count += 1;
                            continue;
                        }
                        Some(_) => {}
                        None => {
                            // 記錄不存在時自動建立（內容稍後由章節任務填入）。
                            // 爬蟲新建章節固定先隱藏，待管理員確認後再顯示。
                            if let Err(e) = create_chapter_with_visibility(
                                db,
                                task.book_id as i32,
                                chapter_num,
                                &title,
                                0,
                                0,
                                0,
                                "",
                                true,
                            )
                            .await
                            {
                                eprintln!(
                                    "[Crawler] 建立章節記錄失敗 book_id={} chapter_num={}: {e}",
                                    task.book_id, chapter_num
                                );
                                continue;
                            }
                        }
                    }

                    let chapter_task_id =
                        match create_crawl_task(db, &chapter_task).await {
                            Ok(id) => id,
                            Err(e) => {
                                eprintln!("[Crawler] 建立章節任務失敗: {e}");
                                continue;
                            }
                        };

                    match task_tx
                        .send(QueuedTask {
                            id: chapter_task_id,
                            task: chapter_task,
                        })
                        .await
                    {
                        Ok(_) => created_count += 1,
                        Err(e) => {
                            eprintln!("[Crawler] 提交章節任務失敗: {e}");
                            let _ = mark_crawl_task_finished(
                                db,
                                chapter_task_id,
                                "failed",
                                false,
                                Some("任務佇列已關閉"),
                            )
                            .await;
                        }
                    }
                }

                // 列表任務標記為成功
                if let Err(e) = mark_crawl_task_finished(
                    db,
                    task_id,
                    "success",
                    fetched.via_sidecar,
                    None,
                )
                .await
                {
                    eprintln!("[Crawler] 更新列表任務狀態失敗 id={task_id}: {e}");
                }

                // 為列表任務寫入 crawl_logs（chapter_num = 0 代表列表階段）
                if let Some(crawl_book_id) = task.crawl_book_id {
                    if let Err(log_err) =
                        create_crawl_log(db, crawl_book_id, 0, None, "success", None).await
                    {
                        eprintln!("[Crawler] 寫入 crawl_logs 失敗: {log_err}");
                    }
                }

                log::info!(
                    "[Crawler] 章節列表完成 crawl_book_id={:?} target_url={} 建立 {} 個章節任務（跳過 {} 個已有正文）",
                    task.crawl_book_id,
                    task.target_url,
                    created_count,
                    skipped_count
                );

                Ok(())
            }
            "chapter" | _ => {
                Self::process_chapter_task(
                    task_id, task, client, localizer, storage, db
                ).await
            }
        }
    }

    /// 處理單章抓取任務：抓取內容 → 清洗本地化 → 寫入儲存 → 更新任務狀態
    async fn process_chapter_task(
        task_id: i32,
        task: CrawlTask,
        client: &reqwest::Client,
        localizer: &TwLocalizer,
        storage: &NovelStorage,
        db: &SqlitePool,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let result: Result<(bool, bool), Box<dyn std::error::Error + Send + Sync>> = async {
            let fetched = fetch_html_with_fallback(
                &task.target_url,
                &task.content_selector,
                client,
                task.use_sidecar,
                task.referer.as_deref(),
                ValidateMode::Content,
            )
            .await
            .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> {
                eprintln!("[Crawler] 抓取失敗 {}: {e}", task.target_url);
                e.into()
            })?;

            let stored =
                Self::store_chapter(&task, &fetched.html, localizer, storage, db).await?;
            Ok((stored, fetched.via_sidecar))
        }
        .await;

        // stored=false 表示章節已有正文且未允許覆寫 → 任務視為成功但日誌記為 skipped
        let (status, log_status, _stored, via_sidecar, err_msg) = match &result {
            Ok((stored, via_sidecar)) => (
                "success",
                if *stored { "success" } else { "skipped" },
                *stored,
                *via_sidecar,
                None,
            ),
            Err(e) => ("failed", "failed", false, false, Some(e.to_string())),
        };

        if let Err(e) =
            mark_crawl_task_finished(db, task_id, status, via_sidecar, err_msg.as_deref()).await
        {
            eprintln!("[Crawler] 更新任務狀態失敗 id={task_id}: {e}");
        }

        // 若任務帶有 crawl_book_id，同步寫入爬取日誌（success / skipped / failed）
        if let Some(crawl_book_id) = task.crawl_book_id {
            if let Err(log_err) = create_crawl_log(
                db,
                crawl_book_id,
                task.chapter_index as i32,
                task.chapter_title.as_deref(),
                log_status,
                err_msg.as_deref(),
            )
            .await
            {
                eprintln!("[Crawler] 寫入 crawl_logs 失敗: {log_err}");
            }

            // 實際寫入或既有內容已存在（skipped）都視為該章已處理，更新爬取進度
            // （章節號取較大者，避免兩階段任務亂序造成回退）
            if status == "success" {
                if let Err(e) = update_crawl_book_last_chapter(
                    db,
                    crawl_book_id,
                    task.chapter_index as i32,
                    Some(&task.target_url),
                )
                .await
                {
                    eprintln!("[Crawler] 更新爬取進度失敗: {e}");
                }
            }
        }

        result.map(|_| ())
    }

    /// 解析章節列表 HTML，擷取所有章節 URL 與標題（純同步函數）
    ///
    /// 刻意設計為同步函數：`scraper::Html` 內部含 `Cell<usize>`，不是 `Send`，
    /// 若跨越 `.await` 邊界會讓 `tokio::spawn` 的 future 不符合 `Send` 限制。
    /// 因此固定採「async 抓 HTML → 同步解析 → async 提交任務」三段式流程。
    fn process_list_task_sync(
        task: &CrawlTask,
        fetched_html: &str,
        filter: &ListFilter,
    ) -> Result<Vec<CrawlTask>, Box<dyn std::error::Error + Send + Sync>> {
        let list_selector = task.list_selector.as_deref().ok_or_else(|| {
            Box::<dyn std::error::Error + Send + Sync>::from(
                "list 任務缺少 list_selector".to_string(),
            )
        })?;

        // 解析章節列表 HTML，擷取所有章節 URL 與標題
        let document = Html::parse_document(fetched_html);
        let list_selector_obj = Selector::parse(list_selector)
            .map_err(|e| format!("無效的章節列表選擇器 {list_selector}: {e}"))?;

        let mut entries: Vec<(String, Option<String>)> = Vec::new();
        for element in document.select(&list_selector_obj) {
            let Some(href) = element.value().attr("href") else {
                continue;
            };
            let href = href.trim();
            if href.is_empty() {
                continue;
            }
            let title = element.text().collect::<String>().trim().to_string();
            entries.push((
                href.to_string(),
                if title.is_empty() { None } else { Some(title) },
            ));
        }

        // document 於此丟棄，不會跨越 await 邊界
        drop(document);

        if entries.is_empty() {
            return Err(format!("來源網站未解析到任何章節：{}", task.target_url).into());
        }

        log::info!(
            "[Crawler] 來源網站 {} 解析到 {} 個章節",
            task.target_url,
            entries.len()
        );

        // 以章節列表頁 URL 作為 base，正規化相對路徑
        let base_url = reqwest::Url::parse(&task.target_url)
            .map_err(|e| format!("無效的章節列表 URL {}: {e}", task.target_url))?;

        // 套用開始/結束章節標題與續爬進度過濾；章節序號取自標題「第N章」，
        // 沒有編號時才依清單順序補號，避免來源清單插入修訂章造成整體錯位。
        let planned = plan_chapter_tasks(&entries, filter)?;

        if planned.is_empty() {
            log::info!(
                "[Crawler] 章節列表過濾後沒有需要爬取的章節 crawl_book_id={:?} last={:?}",
                task.crawl_book_id,
                filter.after_chapter_num
            );
            return Ok(Vec::new());
        }

        log::info!(
            "[Crawler] 章節列表過濾後準備爬取 {} 章，從第 {} 章開始",
            planned.len(),
            planned.first().map(|(num, _, _)| *num).unwrap_or(0)
        );

        let mut chapter_tasks = Vec::with_capacity(planned.len());
        for (chapter_num, href, title) in planned {
            let full_url = match base_url.join(&href) {
                Ok(url) => url.to_string(),
                Err(_) => href,
            };

            chapter_tasks.push(CrawlTask {
                book_id: task.book_id,
                chapter_index: chapter_num,
                target_url: full_url,
                content_selector: task.content_selector.clone(),
                crawl_book_id: task.crawl_book_id,
                use_sidecar: task.use_sidecar,
                referer: Some(task.target_url.clone()),
                task_type: "chapter".to_string(),
                list_selector: None,
                list_url: Some(task.target_url.clone()),
                title_selector: task.title_selector.clone(),
                chapter_title: title,
                overwrite: task.overwrite,
                start_chapter_num: None,
            });
        }

        Ok(chapter_tasks)
    }

    /// 依 crawl_book_id 讀取該書的文字處理設定；無設定時回傳預設值（皆開啟）。
    async fn crawl_text_options_for(
        db: &SqlitePool,
        crawl_book_id: Option<i32>,
    ) -> Result<CrawlTextOptions, Box<dyn std::error::Error + Send + Sync>> {
        let Some(crawl_book_id) = crawl_book_id else {
            return Ok(CrawlTextOptions::default());
        };
        let crawl_book = get_crawl_book_by_id(db, crawl_book_id)
            .await?
            .ok_or("crawl book not found")?;
        Ok(CrawlTextOptions {
            clean_enabled: crawl_book.clean_enabled,
            clean_regex: crawl_book.clean_regex,
            convert_enabled: crawl_book.convert_enabled,
        })
    }

    /// 清洗 + 本地化 → 寫入 zstd 儲存 → 更新 chapters 表。
    ///
    /// 回傳 `Ok(false)` 表示章節已有正文且未允許覆寫，因此跳過寫入。
    async fn store_chapter(
        task: &CrawlTask,
        html: &str,
        localizer: &TwLocalizer,
        storage: &NovelStorage,
        db: &SqlitePool,
    ) -> Result<bool, Box<dyn std::error::Error + Send + Sync>> {
        // 先確認 chapters 記錄存在：UPDATE 影響 0 列時不該先把內容寫進 book.dat
        let existing: Option<(i32, i64)> = sqlx::query_as(
            "SELECT id, content_length FROM chapters WHERE book_id = ?1 AND chapter_num = ?2",
        )
        .bind(task.book_id as i32)
        .bind(task.chapter_index as i32)
        .fetch_optional(db)
        .await?;
        let Some((_, content_length)) = existing else {
            return Err(format!(
                "chapter record not found: book_id={} chapter_index={}",
                task.book_id, task.chapter_index
            )
            .into());
        };

        // 防覆寫：已有正文的章節只允許在 overwrite=true 時重新寫入
        if content_length > 0 && !task.overwrite {
            log::info!(
                "[Crawler] 章節已有正文，跳過 book_id={} chapter_index={}",
                task.book_id,
                task.chapter_index
            );
            return Ok(false);
        }

        // 依該書設定決定是否清洗與是否簡繁轉換
        let options = Self::crawl_text_options_for(db, task.crawl_book_id).await?;

        // 清洗 + 本地化（依 CrawlTextOptions 決定是否清洗與是否轉簡→繁）
        let clean_content =
            extract_clean_and_localize(html, &task.content_selector, localizer, Some(&options))?;

        // 寫入 zstd 壓縮儲存（內容 hash 去重）
        let outcome = storage.append_chapter_dedup(&clean_content).await?;
        let (offset, length) = (outcome.offset, outcome.length);
        let word_count = clean_content.chars().count() as i64;
        let adult_stats = crate::content_auditor::analyze(&clean_content);

        // 章節標題：優先使用章節內容頁的 title_selector，其次用章節列表頁解析到的標題
        let raw_title = Self::extract_chapter_title(task, html)
            .or_else(|| task.chapter_title.clone());
        let title = match raw_title {
            Some(t) => Some(transform_title(&t, &options, localizer)?),
            None => None,
        };

        // 更新 SQLite chapters 表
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
        .bind(title.as_deref())
        .bind(adult_stats.adult_ratio)
        .bind(adult_stats.effective_char_count)
        .bind(adult_stats.adult_effective_char_count)
        .execute(db)
        .await?
        .rows_affected();
        if affected == 0 {
            return Err(format!(
                "chapter record disappeared during crawl: book_id={} chapter_index={}",
                task.book_id, task.chapter_index
            )
            .into());
        }

        recalc_book_word_count(db, task.book_id as i32).await?;
        touch_book_updated_at(db, task.book_id as i32).await?;

        log::info!(
            "[Crawler] 完成 book_id={} chapter_index={} offset={} length={} deduped={}",
            task.book_id,
            task.chapter_index,
            offset,
            length,
            outcome.deduped
        );

        Ok(true)
    }

    /// 依 `title_selector` 從章節內容頁擷取章節標題（無選擇器或找不到時回傳 None）
    fn extract_chapter_title(task: &CrawlTask, html: &str) -> Option<String> {
        let selector_str = task.title_selector.as_deref()?;

        let document = Html::parse_document(html);
        let selector = Selector::parse(selector_str).ok()?;
        let title = document
            .select(&selector)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string())
            .filter(|t| !t.is_empty())?;

        Some(title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_arabic_chapter_number() {
        assert_eq!(parse_chapter_number("第12章 開天"), Some(12));
        assert_eq!(parse_chapter_number("第1章"), Some(1));
        assert_eq!(parse_chapter_number("第159章"), Some(159));
    }

    #[test]
    fn parses_chinese_chapter_number() {
        assert_eq!(parse_chapter_number("第一章"), Some(1));
        assert_eq!(parse_chapter_number("第十六章"), Some(16));
        assert_eq!(parse_chapter_number("第十七章"), Some(17));
        assert_eq!(parse_chapter_number("第二十章"), Some(20));
        assert_eq!(parse_chapter_number("第一百零五章"), Some(105));
    }

    #[test]
    fn parses_thousands_and_ten_thousands_in_chapter_numbers() {
        assert_eq!(
            parse_chapter_number("第一千一百五十章 ：劉二萌"),
            Some(1150)
        );
        assert_eq!(parse_chapter_number("第一千一百五十一章"), Some(1151));
        assert_eq!(parse_chapter_number("第兩千章"), Some(2000));
        assert_eq!(parse_chapter_number("第一萬零一章"), Some(10_001));
    }

    #[test]
    fn skips_volume_titles_without_shifting_chapter_numbers() {
        let entries = vec![
            ("/v/1".to_string(), Some("第一卷".to_string())),
            ("/c/1".to_string(), Some("第一章".to_string())),
            ("/v/2".to_string(), Some("第二卷".to_string())),
            ("/c/2".to_string(), Some("第二章".to_string())),
            (
                "/c/1150".to_string(),
                Some("第一千一百五十章 ：劉二萌".to_string()),
            ),
        ];

        let numbers = assign_chapter_numbers(&entries);
        assert_eq!(
            numbers,
            vec![None, Some(1), None, Some(2), Some(1150)]
        );
    }

    #[test]
    fn ignores_titles_without_chapter_number() {
        assert_eq!(parse_chapter_number("序章"), None);
        assert_eq!(parse_chapter_number("公告"), None);
        assert_eq!(parse_chapter_number(""), None);
    }

    #[test]
    fn assigns_numbers_from_titles_and_skips_duplicates() {
        // 來源清單在第 74 筆插入修訂章（第69~73章（修）），會讓後續順序整體錯位，
        // 因此章節序號必須取自標題本身而非清單位置。
        let mut entries: Vec<(String, Option<String>)> = Vec::new();
        for n in 1..=73u32 {
            entries.push((format!("/c/{n}"), Some(format!("第{n}章"))));
        }
        for n in 69..=73u32 {
            entries.push((format!("/c/{n}-fix"), Some(format!("第{n}章（修）"))));
        }
        for n in 74..=80u32 {
            entries.push((format!("/c/{n}"), Some(format!("第{n}章"))));
        }

        let numbers = assign_chapter_numbers(&entries);

        assert_eq!(numbers.len(), entries.len());
        // 前 73 筆為 1..73
        for i in 0..73 {
            assert_eq!(numbers[i], Some(i as u32 + 1));
        }
        // 修訂章編號重複 → 跳過（None）
        for i in 73..78 {
            assert_eq!(numbers[i], None, "修訂章不應覆寫既有章節");
        }
        // 後續章節仍依標題編號對齊（74..80），不受修訂章影響
        for (offset, n) in (74..=80u32).enumerate() {
            assert_eq!(numbers[78 + offset], Some(n));
        }
    }

    #[test]
    fn falls_back_to_list_order_without_numbers() {
        let entries = vec![
            ("/c/a".to_string(), Some("開篇".to_string())),
            ("/c/b".to_string(), Some("楔子".to_string())),
            ("/c/c".to_string(), None),
        ];

        let numbers = assign_chapter_numbers(&entries);
        assert_eq!(numbers, vec![Some(1), Some(2), Some(3)]);
    }

    fn numbered_entries(from: u32, to: u32) -> Vec<(String, Option<String>)> {
        (from..=to)
            .map(|n| (format!("/c/{n}"), Some(format!("第{n}章 標題{n}"))))
            .collect()
    }

    #[test]
    fn plan_filters_by_start_and_end_title() {
        let entries = numbered_entries(1, 10);
        let filter = ListFilter {
            start_chapter_title: Some("第3章".to_string()),
            end_chapter_title: Some("第5章".to_string()),
            after_chapter_num: None,
        };

        let planned = plan_chapter_tasks(&entries, &filter).unwrap();
        let nums: Vec<u32> = planned.iter().map(|(n, _, _)| *n).collect();
        assert_eq!(nums, vec![3, 4, 5]);
    }

    #[test]
    fn plan_skips_already_crawled_chapters() {
        // 使用者設定「第87章」開始，且 last_crawled=86 → 只應建立 87 以後的任務
        let entries = numbered_entries(80, 90);
        let filter = ListFilter {
            start_chapter_title: Some("第87章".to_string()),
            end_chapter_title: None,
            after_chapter_num: Some(86),
        };

        let planned = plan_chapter_tasks(&entries, &filter).unwrap();
        let nums: Vec<u32> = planned.iter().map(|(n, _, _)| *n).collect();
        assert_eq!(nums, vec![87, 88, 89, 90]);
    }

    #[test]
    fn plan_excludes_previously_crawled_within_range() {
        // 起點標題早於 last_crawled 時，仍不可重爬既有章節
        let entries = numbered_entries(1, 10);
        let filter = ListFilter {
            start_chapter_title: Some("第2章".to_string()),
            end_chapter_title: None,
            after_chapter_num: Some(6),
        };

        let planned = plan_chapter_tasks(&entries, &filter).unwrap();
        let nums: Vec<u32> = planned.iter().map(|(n, _, _)| *n).collect();
        assert_eq!(nums, vec![7, 8, 9, 10]);
    }

    #[test]
    fn plan_returns_empty_when_nothing_new() {
        let entries = numbered_entries(1, 10);
        let filter = ListFilter {
            start_chapter_title: None,
            end_chapter_title: None,
            after_chapter_num: Some(10),
        };

        let planned = plan_chapter_tasks(&entries, &filter).unwrap();
        assert!(planned.is_empty());
    }

    #[test]
    fn plan_errors_when_start_title_missing() {
        let entries = numbered_entries(1, 10);
        let filter = ListFilter {
            start_chapter_title: Some("第99章".to_string()),
            ..Default::default()
        };

        let err = plan_chapter_tasks(&entries, &filter)
            .unwrap_err()
            .to_string();
        assert!(err.contains("找不到開始章節標題"), "err={err}");
    }

    #[test]
    fn resolve_after_prefers_later_of_progress_and_explicit_start() {
        assert_eq!(resolve_after_chapter_num(Some(105), Some(87), false), Some(105));
        assert_eq!(resolve_after_chapter_num(Some(105), Some(120), false), Some(119));
        assert_eq!(resolve_after_chapter_num(None, Some(87), false), Some(86));
        assert_eq!(resolve_after_chapter_num(Some(105), None, false), Some(105));
        assert_eq!(resolve_after_chapter_num(None, None, false), None);
    }

    #[test]
    fn resolve_after_ignores_progress_when_overwriting() {
        assert_eq!(resolve_after_chapter_num(Some(105), Some(87), true), Some(86));
        assert_eq!(resolve_after_chapter_num(Some(105), None, true), None);
        // 0 視為未指定
        assert_eq!(resolve_after_chapter_num(Some(105), Some(0), true), None);
    }

    #[test]
    fn list_filter_treats_negative_progress_as_zero() {
        let crawl_book = crate::db::models::CrawlBook {
            id: 1,
            book_id: 1,
            source_id: 1,
            source_book_id: "50949".to_string(),
            source_book_url: None,
            start_chapter_title: Some("  第87章  ".to_string()),
            end_chapter_title: Some("".to_string()),
            is_enabled: true,
            last_crawled_chapter_num: -1,
            last_crawled_at: None,
            crawl_count: 0,
            next_crawl_at: None,
            crawl_interval: None,
            last_crawled_chapter_url: None,
            clean_enabled: true,
            clean_regex: None,
            convert_enabled: true,
            created_at: String::new(),
            updated_at: String::new(),
        };

        let filter = ListFilter::from_crawl_book(Some(&crawl_book));
        assert_eq!(filter.start_chapter_title.as_deref(), Some("第87章"));
        assert_eq!(filter.end_chapter_title, None);
        assert_eq!(filter.after_chapter_num, Some(0));
    }
}
