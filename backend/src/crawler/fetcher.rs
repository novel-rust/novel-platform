//! 抓取器：Fast Path（reqwest 直連）+ 可選 Sidecar Slow Path（外部渲染通道）。
//!
//! 來源網站可設定 `use_sidecar`，啟用後該來源的抓取改走獨立運行的
//! Playwright Sidecar（預設 `http://127.0.0.1:3001/render?url=...`），
//! 供已知反爬網站取得經瀏覽器渲染後的 HTML。

use scraper::{Html, Selector};
use std::sync::{OnceLock, RwLock};
use urlencoding::encode;

use crate::crawler::sidecar::SidecarState;

/// settings 表中儲存「外部 Sidecar 服務位址」的 key
pub const SIDECAR_SETTING_KEY: &str = "crawler_sidecar_url";

/// 判定 HTML 是否內容異常（正文節點不存在或文字過短）。
///
/// 注意：先看正文節點再判斷，避免正常頁面因頁尾含 Turnstile /
/// Cloudflare 腳本而被誤判為 challenge。
pub fn is_blocked_or_invalid(html: &str, selector_str: &str) -> bool {
    let document = Html::parse_document(html);
    if let Ok(selector) = Selector::parse(selector_str) {
        if let Some(element) = document.select(&selector).next() {
            let text_len = element.text().collect::<String>().trim().len();
            return text_len < 50;
        }
    }
    true
}

/// 抓取後的驗證策略。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidateMode {
    /// 章節內容頁：選擇器命中節點，且文字長度需達標（>= 50）
    Content,
    /// 章節列表頁：選擇器命中至少一個節點即可
    /// （章節連結文字通常只有幾個字，用內容頁的長度標準會誤判為空）
    List,
}

/// 依驗證策略判定抓取結果是否無效。
pub fn is_invalid_result(html: &str, selector_str: &str, mode: ValidateMode) -> bool {
    match mode {
        ValidateMode::Content => is_blocked_or_invalid(html, selector_str),
        ValidateMode::List => {
            let document = Html::parse_document(html);
            match Selector::parse(selector_str) {
                Ok(selector) => document.select(&selector).next().is_none(),
                Err(_) => true,
            }
        }
    }
}

/// 僅用於錯誤訊息分類：HTML 是否看起來像反爬 challenge 頁。
pub fn looks_like_challenge(html: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "cf-browser-verification",
        "Just a moment...",
        "Enable JavaScript and cookies",
        "Checking your browser",
        "Access Denied",
        "429 Too Many Requests",
        "cf_chl_opt",
        "cf-challenge",
        "challenge-platform",
        "challenges.cloudflare.com",
        "Verifying you are human",
        "Attention Required! | Cloudflare",
        "cf-error-details",
    ];
    KEYWORDS.iter().any(|keyword| html.contains(keyword))
}

/// Fast Path：Rust reqwest 高速直連抓取。
/// 若遭遇反爬，回傳 Err，由上層決定是否進入 Sidecar（Phase 3）。
pub async fn fetch_html_fast(
    url: &str,
    selector_str: &str,
    client: &reqwest::Client,
    referer: Option<&str>,
    mode: ValidateMode,
) -> Result<String, String> {
    let mut request = client.get(url);
    if let Some(referer) = referer.filter(|value| !value.trim().is_empty()) {
        request = request.header(reqwest::header::REFERER, referer);
    }
    let resp = request
        .send()
        .await
        .map_err(|e| format!("請求失敗: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("HTTP 狀態碼: {}", resp.status()));
    }

    let html = resp
        .text()
        .await
        .map_err(|e| format!("讀取 HTML 失敗: {}", e))?;

    if is_invalid_result(&html, selector_str, mode) {
        return Err(if looks_like_challenge(&html) {
            "Fast Path 偵測到反爬 challenge 頁面".to_string()
        } else {
            "Fast Path 偵測到反爬攔截或正文內容為空".to_string()
        });
    }

    Ok(html)
}

/// 預設 Sidecar 服務位址：環境變數 `SIDECAR_URL`，否則 `http://127.0.0.1:3001`。
pub fn default_sidecar_base() -> String {
    std::env::var("SIDECAR_URL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:3001".to_string())
}

static SIDECAR_BASE: OnceLock<RwLock<String>> = OnceLock::new();

fn sidecar_lock() -> &'static RwLock<String> {
    SIDECAR_BASE.get_or_init(|| RwLock::new(default_sidecar_base()))
}

/// 目前使用的 Sidecar 服務位址（可由後台設定覆蓋，重啟後仍保留）。
pub fn sidecar_base() -> String {
    sidecar_lock()
        .read()
        .map(|v| v.clone())
        .unwrap_or_else(|_| default_sidecar_base())
}

/// 更新 Sidecar 服務位址（後台儲存設定時呼叫）。
pub fn set_sidecar_base(url: &str) {
    if let Ok(mut guard) = sidecar_lock().write() {
        *guard = url.to_string();
    }
}

/// 建構 Sidecar 端點 URL（`/render?url=<encoded>`）
pub fn sidecar_render_url(sidecar_base: &str, url: &str) -> String {
    format!(
        "{}/render?url={}",
        sidecar_base.trim_end_matches('/'),
        encode(url)
    )
}

/// 建構帶 selector 的 Sidecar 端點 URL，讓 Sidecar 精準等待正文節點。
pub fn sidecar_render_url_with_selector(
    sidecar_base: &str,
    url: &str,
    selector: Option<&str>,
    referer: Option<&str>,
) -> String {
    let mut render_url = sidecar_render_url(sidecar_base, url);
    if let Some(selector) = selector.filter(|value| !value.trim().is_empty()) {
        render_url.push_str("&selector=");
        render_url.push_str(&encode(selector));
    }
    if let Some(referer) = referer.filter(|value| !value.trim().is_empty()) {
        render_url.push_str("&referer=");
        render_url.push_str(&encode(referer));
    }
    render_url
}

/// Slow Path：透過外部 Sidecar（Playwright 渲染）抓取 HTML。
///
/// - 端點：`GET {sidecar_base}/render?url=<encoded>&selector=<encoded>`。
/// - 逾時：60 秒（瀏覽器渲染較慢）。
/// - 會讀取 `X-Challenge` / `X-Content-Found`，並再次驗證正文。
///
/// 呼叫端需先以 [`SidecarState::can_attempt`] 確認熔斷狀態。
pub async fn fetch_html_sidecar(
    url: &str,
    selector_str: &str,
    client: &reqwest::Client,
    sidecar_base: &str,
    referer: Option<&str>,
    mode: ValidateMode,
) -> Result<String, String> {
    let render_url =
        sidecar_render_url_with_selector(sidecar_base, url, Some(selector_str), referer);

    // Sidecar 端含 challenge 與一次重試，可能需要 30-120 秒；預留網路與排隊緩衝。
    // 可用 SIDECAR_HTTP_TIMEOUT_SECS 覆寫（最低 30 秒）。
    let timeout_secs = std::env::var("SIDECAR_HTTP_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value >= 30)
        .unwrap_or(120);

    let resp = client
        .get(&render_url)
        .timeout(std::time::Duration::from_secs(timeout_secs))
        .send()
        .await
        .map_err(|e| format!("Sidecar 請求失敗（{sidecar_base}）: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Sidecar HTTP 狀態碼: {}", resp.status()));
    }

    // 必須在 resp.text() 取用 body 前讀取標頭
    let challenge = resp
        .headers()
        .get("x-challenge")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let content_missing = resp
        .headers()
        .get("x-content-found")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.eq_ignore_ascii_case("false"))
        .unwrap_or(false);

    let html = resp
        .text()
        .await
        .map_err(|e| format!("Sidecar 讀取 HTML 失敗: {e}"))?;

    if challenge {
        return Err("Sidecar 仍遭反爬 challenge 攔截（Cloudflare/Turnstile）".to_string());
    }

    // List 模式由 HTML 的實際 selector 驗證；Sidecar 的 contentReady 只取第一個
    // 匹配元素，對章節列表（第一個 <a> 可能只有「第一卷」）容易誤判。
    if content_missing && mode == ValidateMode::Content {
        return Err("Sidecar 未找到正文節點或正文為空".to_string());
    }

    if is_invalid_result(&html, selector_str, mode) {
        return Err(if looks_like_challenge(&html) {
            "Sidecar 回傳內容仍遭反爬 challenge 攔截".to_string()
        } else {
            "Sidecar 回傳正文為空或過短".to_string()
        });
    }

    Ok(html)
}

/// 取得 Sidecar 專用併發許可後執行渲染，並統一更新熔斷狀態。
async fn try_sidecar(
    url: &str,
    selector_str: &str,
    client: &reqwest::Client,
    base: &str,
    referer: Option<&str>,
    mode: ValidateMode,
) -> Result<String, String> {
    let state = SidecarState::global();

    // 與 Fast Path 分離的 Semaphore：即使 Sidecar 很慢，也不會無限佔用 Worker
    let _permit = match crate::crawler::sidecar::acquire_request_permit().await {
        Some(permit) => permit,
        None => {
            let err = "Sidecar 請求排隊逾時，視為過載".to_string();
            state.record_failure(&err);
            return Err(err);
        }
    };

    let result = fetch_html_sidecar(url, selector_str, client, base, referer, mode).await;

    match &result {
        Ok(_) => state.record_success(),
        Err(err) => state.record_failure(err),
    }

    result
}

/// 抓取結果：保留 HTML 與是否實際使用 Sidecar（供任務狀態記錄）。
#[derive(Debug, Clone)]
pub struct FetchResult {
    pub html: String,
    pub via_sidecar: bool,
}

/// 依來源設定抓取 HTML，並在 Fast Path 失敗時自動升級 Sidecar（Slow Path）。
///
/// - `prefer_sidecar = true`：直接走 Sidecar（已知反爬來源），但仍受熔斷器約束。
/// - `prefer_sidecar = false`：先走 Fast Path；失敗且熔斷器允許時自動改走 Sidecar。
/// - 兩者皆失敗時回傳同時包含兩個原因的錯誤字串。
pub async fn fetch_html_with_fallback(
    url: &str,
    selector_str: &str,
    client: &reqwest::Client,
    prefer_sidecar: bool,
    referer: Option<&str>,
    mode: ValidateMode,
) -> Result<FetchResult, String> {
    let state = SidecarState::global();
    let base = sidecar_base();

    if prefer_sidecar {
        if !state.can_attempt() {
            return Err(format!(
                "Sidecar Slow Path 已停用或熔斷中（{base}），略過抓取"
            ));
        }

        let html = try_sidecar(url, selector_str, client, &base, referer, mode).await?;
        return Ok(FetchResult {
            html,
            via_sidecar: true,
        });
    }

    match fetch_html_fast(url, selector_str, client, referer, mode).await {
        Ok(html) => Ok(FetchResult {
            html,
            via_sidecar: false,
        }),
        Err(fast_err) => {
            state.record_fast_failure();

            if !state.can_attempt() {
                return Err(format!(
                    "Fast Path 失敗（{fast_err}）；Sidecar 已停用或熔斷中"
                ));
            }

            log::warn!("[Crawler] Fast Path 失敗，切換 Sidecar：{url}（{fast_err}）");

            match try_sidecar(url, selector_str, client, &base, referer, mode).await {
                Ok(html) => {
                    log::info!("[Crawler] Sidecar Slow Path 成功：{url}");
                    Ok(FetchResult {
                        html,
                        via_sidecar: true,
                    })
                }
                Err(sidecar_err) => Err(format!(
                    "Fast Path 失敗：{fast_err}；Sidecar 失敗：{sidecar_err}"
                )),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELECTOR: &str = "#content";

    fn valid_html() -> String {
        format!(
            "<html><body><div id=\"content\">{}</div></body></html>",
            "這是一段足夠長的正文內容，用來通過五十字元門檻。".repeat(3)
        )
    }

    #[test]
    fn detects_cloudflare_challenge() {
        assert!(is_blocked_or_invalid(
            "<html><title>Just a moment...</title></html>",
            SELECTOR
        ));
    }

    #[test]
    fn list_mode_accepts_short_link_text() {
        // 章節列表的每個 <a> 文字都很短，Content 模式會誤判為空，List 模式則應通過
        let html = r#"<div class="mulu_list"><ul><li><a href="/c/1">第一章</a></li></ul></div>"#;
        assert!(is_invalid_result(html, ".mulu_list li a", ValidateMode::Content));
        assert!(!is_invalid_result(html, ".mulu_list li a", ValidateMode::List));
    }

    #[test]
    fn list_mode_rejects_missing_selector() {
        let html = r#"<div class="other"><a href="/c/1">第一章</a></div>"#;
        assert!(is_invalid_result(html, ".mulu_list li a", ValidateMode::List));
    }

    #[test]
    fn detects_rate_limit_marker() {
        assert!(is_blocked_or_invalid("429 Too Many Requests", SELECTOR));
    }

    #[test]
    fn detects_empty_or_short_content() {
        assert!(is_blocked_or_invalid(
            "<div id=\"content\">太短</div>",
            SELECTOR
        ));
    }

    #[test]
    fn detects_missing_selector() {
        assert!(is_blocked_or_invalid(
            "<html><body>沒有正文節點</body></html>",
            SELECTOR
        ));
    }

    #[test]
    fn accepts_valid_content() {
        assert!(!is_blocked_or_invalid(&valid_html(), SELECTOR));
    }

    #[test]
    fn valid_content_with_challenge_script_is_not_blocked() {
        let html = format!(
            "<html><head><script src=\"https://challenges.cloudflare.com/turnstile/v0/api.js\"></script></head><body><div id=\"content\">{}</div></body></html>",
            "正文".repeat(100)
        );
        assert!(!is_blocked_or_invalid(&html, SELECTOR));
        // 只有錯誤訊息分類會用到 challenge 判斷
        assert!(looks_like_challenge(&html));
    }

    #[test]
    fn render_url_encodes_target() {
        let url = sidecar_render_url("http://127.0.0.1:3001/", "https://example.com/章節?a=1&b=2");

        assert!(url.starts_with("http://127.0.0.1:3001/render?url="));
        assert!(url.contains("%3A%2F%2Fexample.com"));
        assert!(url.contains("%26b%3D2"));
        assert!(!url.contains(' '));
    }

    #[test]
    fn render_url_includes_encoded_selector() {
        let url = sidecar_render_url_with_selector(
            "http://127.0.0.1:3001",
            "https://example.com/chapter/1",
            Some("#content .text"),
            None,
        );

        assert!(url.contains("&selector=%23content%20.text"));
    }

    #[test]
    fn blank_selector_is_omitted() {
        let url = sidecar_render_url_with_selector(
            "http://127.0.0.1:3001",
            "https://e.com",
            Some("  "),
            None,
        );

        assert_eq!(url, "http://127.0.0.1:3001/render?url=https%3A%2F%2Fe.com");
    }
}
