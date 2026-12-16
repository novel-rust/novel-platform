//! HTML 清洗與純文字提取（配合 TwLocalizer 輸出臺灣繁體）

use crate::crawler::locale::TwLocalizer;
use regex::Regex;
use scraper::{Html, Selector};
use std::sync::OnceLock;

/// 每本書的文字處理設定。
///
/// 對應 `crawl_books` 的 `clean_enabled` / `clean_regex` / `convert_enabled`。
#[derive(Debug, Clone)]
pub struct CrawlTextOptions {
    /// 是否啟用清洗（移除每行尾空格、內建廣告與自訂正則過濾）
    pub clean_enabled: bool,
    /// 清洗時套用的自訂正則表達式，空 = 不套用
    pub clean_regex: Option<String>,
    /// 是否開啟簡體→繁體（臺灣）轉換
    pub convert_enabled: bool,
}

impl Default for CrawlTextOptions {
    fn default() -> Self {
        Self {
            clean_enabled: true,
            clean_regex: None,
            convert_enabled: true,
        }
    }
}

/// 章節正文清洗後的結果（已含可選的簡繁轉換）。
pub struct CleanedChapterData {
    pub book_id: u64,
    pub chapter_index: u32,
    pub clean_content: String,
}

/// 內建廣告過濾規則（與舊版 sanitize_text 一致）。
fn ad_regex() -> &'static Regex {
    static AD_RE: OnceLock<Regex> = OnceLock::new();
    AD_RE.get_or_init(|| {
        Regex::new(r"(?i)(本章未完，[请請]點[击擊]下一[页頁][继繼續][阅閱讀]|最新章[节節][请請][访訪問].*|手[机機]用[户戶][请請][浏瀏覽].*|www\.[a-zA-Z0-9-]+\.[a-z]+)").unwrap()
    })
}

/// 壓縮多個連續換行的規則。
fn multi_newline_regex() -> &'static Regex {
    static MULTI_NEWLINE_RE: OnceLock<Regex> = OnceLock::new();
    MULTI_NEWLINE_RE.get_or_init(|| Regex::new(r"\n{2,}").unwrap())
}

/// `<br>` 與 `</p>` 轉為換行的規則。
fn br_regex() -> &'static Regex {
    static BR_RE: OnceLock<Regex> = OnceLock::new();
    BR_RE.get_or_init(|| Regex::new(r"(?i)<br\s*/?>|</p>").unwrap())
}

/// 從 HTML 節點擷取純文字（只做 `<br>`/`</p>` 轉換與純文字提取，不做清洗）。
pub fn extract_raw_text(html: &str, selector_str: &str) -> Result<String, String> {
    let document = Html::parse_document(html);
    let selector = Selector::parse(selector_str).map_err(|_| "無效的 CSS 選擇器")?;

    let element = document
        .select(&selector)
        .next()
        .ok_or("找不到目標正文節點")?;

    let raw_html_fragment = element.inner_html();
    let with_newlines = br_regex().replace_all(&raw_html_fragment, "\n");

    let fragment_doc = Html::parse_fragment(&with_newlines);
    let raw_text: String = fragment_doc.root_element().text().collect();

    Ok(raw_text)
}

/// 依設定清洗純文字。
///
/// - `clean_enabled = false`：直接回傳原始文字（不做任何處理）。
/// - `clean_enabled = true`：套用內建廣告規則、自訂正則、每行 trim、移除空行、
///   壓縮連續換行。不加段落首行縮進。
pub fn clean_text(text: &str, options: &CrawlTextOptions) -> Result<String, String> {
    if !options.clean_enabled {
        return Ok(text.to_string());
    }

    let no_ads = ad_regex().replace_all(text, "");

    let text = match &options.clean_regex {
        Some(re) => {
            let re =
                Regex::new(re).map_err(|e| format!("無效的清洗正則表達式: {e}"))?;
            re.replace_all(&no_ads, "").to_string()
        }
        None => no_ads.to_string(),
    };

    let cleaned_lines: Vec<String> = text
        .lines()
        .map(|line| {
            line.trim_matches(|c: char| c.is_whitespace() || c == '\u{3000}')
                .to_string()
        })
        .filter(|line| !line.is_empty())
        .collect();

    let joined = cleaned_lines.join("\n");
    Ok(multi_newline_regex().replace_all(&joined, "\n").to_string())
}

/// 依設定轉換章節標題（輕量：trim、自訂正則、內建廣告規則、簡繁轉換；不做多行清洗）。
pub fn transform_title(
    title: &str,
    options: &CrawlTextOptions,
    localizer: &TwLocalizer,
) -> Result<String, String> {
    let mut text = title
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{3000}')
        .to_string();

    if options.clean_enabled {
        text = ad_regex().replace_all(&text, "").to_string();
        text = text
            .trim_matches(|c: char| c.is_whitespace() || c == '\u{3000}')
            .to_string();

        if let Some(re) = &options.clean_regex {
            let re = Regex::new(re).map_err(|e| format!("無效的清洗正則表達式: {e}"))?;
            text = re.replace_all(&text, "").to_string();
            text = text
                .trim_matches(|c: char| c.is_whitespace() || c == '\u{3000}')
                .to_string();
        }
    }

    if options.convert_enabled {
        text = localizer.convert_to_tw(&text);
    }

    Ok(text)
}

/// 清洗 + 本地化（依 `CrawlTextOptions` 決定是否清洗與是否轉簡→繁）。
///
/// `options` 為 `None` 時採用預設值（清洗開、轉換開、無自訂正則），
/// 與舊版 `extract_clean_and_localize` 行為一致。
pub fn extract_clean_and_localize(
    html: &str,
    selector_str: &str,
    localizer: &TwLocalizer,
    options: Option<&CrawlTextOptions>,
) -> Result<String, String> {
    let default_options = CrawlTextOptions::default();
    let options = options.unwrap_or(&default_options);

    let raw_text = extract_raw_text(html, selector_str)?;
    let cleaned = clean_text(&raw_text, options)?;

    if options.convert_enabled {
        Ok(localizer.convert_to_tw(&cleaned))
    } else {
        Ok(cleaned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_localizer() -> TwLocalizer {
        TwLocalizer::new().unwrap()
    }

    #[test]
    fn clean_text_disabled_returns_raw() {
        let options = CrawlTextOptions {
            clean_enabled: false,
            clean_regex: None,
            convert_enabled: true,
        };
        let result = clean_text("  第 1 章  \n廣告內容\n", &options).unwrap();
        assert_eq!(result, "  第 1 章  \n廣告內容\n");
    }

    #[test]
    fn clean_text_trims_and_removes_empty_lines() {
        let options = CrawlTextOptions::default();
        let result = clean_text("  第 1 章  \n\n   內容行  \n", &options).unwrap();
        assert_eq!(result, "第 1 章\n內容行");
    }

    #[test]
    fn clean_text_applies_custom_regex() {
        let options = CrawlTextOptions {
            clean_enabled: true,
            clean_regex: Some(r"尾碼\d+".to_string()),
            convert_enabled: false,
        };
        let result = clean_text("內容尾碼123\n第二行尾碼999", &options).unwrap();
        assert_eq!(result, "內容\n第二行");
    }

    #[test]
    fn clean_text_invalid_regex_errors() {
        let options = CrawlTextOptions {
            clean_enabled: true,
            clean_regex: Some("[(unclosed".to_string()),
            convert_enabled: false,
        };
        let result = clean_text("abc", &options);
        assert!(result.is_err());
    }

    #[test]
    fn clean_text_no_indent() {
        let options = CrawlTextOptions::default();
        let result = clean_text("第一段\n\n第二段", &options).unwrap();
        assert!(!result.starts_with("　　"));
        assert_eq!(result, "第一段\n第二段");
    }

    #[test]
    fn transform_title_converts_and_trims() {
        let options = CrawlTextOptions::default();
        let localizer = default_localizer();
        let result = transform_title("  程序运行在内存中  ", &options, &localizer).unwrap();
        assert_eq!(result, "程式執行在記憶體中");
    }

    #[test]
    fn transform_title_conversion_disabled_keeps_raw() {
        let options = CrawlTextOptions {
            clean_enabled: true,
            clean_regex: None,
            convert_enabled: false,
        };
        let localizer = default_localizer();
        let result = transform_title("  程序运行  ", &options, &localizer).unwrap();
        assert_eq!(result, "程序运行");
    }

    #[test]
    fn extract_clean_and_localize_none_uses_defaults() {
        let html = r#"<html><body><div id="content">程序运行</div></body></html>"#;
        let localizer = default_localizer();
        let result = extract_clean_and_localize(html, "#content", &localizer, None).unwrap();
        assert_eq!(result, "程式執行");
    }
}
