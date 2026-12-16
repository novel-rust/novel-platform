//! 純 Rust 成人內容審查與佔比計算（Content Auditor）。
//!
//! 使用雙層權重詞庫 + Aho-Corasick，在段落級別掃描內容：
//! - Tier 1（高權重 3）：命中即視為成人段落。
//! - Tier 2（低權重 1）：需同段命中至少兩個不同詞（權重和 >= 2）。
//! - 有效字元僅計中文漢字與英數字（含全形英數），排除空白與標點。
//!
//! 詞庫檔案：
//! - `dict_tier1.txt`：高權重詞
//! - `dict_tier2.txt`：低權重詞（載入時會去重、排除與 Tier 1 重疊、排除單字詞）
//!
//! 詞庫與內容都會先經 OpenCC T2S 正規化為簡體，避免繁簡變體漏判。

use aho_corasick::{AhoCorasick, MatchKind};
use ferrous_opencc::{config::BuiltinConfig, OpenCC};
use std::collections::HashSet;
use std::sync::OnceLock;

const TIER1_RAW: &str = include_str!("dict_tier1.txt");
const TIER2_RAW: &str = include_str!("dict_tier2.txt");

const TIER1_WEIGHT: u32 = 3;
const TIER2_WEIGHT: u32 = 1;
const ADULT_SCORE_THRESHOLD: u32 = 2;
const MIN_PARAGRAPH_EFFECTIVE_CHARS: i64 = 5;

/// 單一章節的成人內容統計結果。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AdultContentStats {
    /// 成人內容佔比（整數百分比 0–100）
    pub adult_ratio: i64,
    /// 有效字元總數
    pub effective_char_count: i64,
    /// 被判定為成人段落的有效字元數（用於書籍加權平均）
    pub adult_effective_char_count: i64,
}

struct Auditor {
    ac: AhoCorasick,
    weights: Vec<u32>,
}

fn t2s() -> &'static OpenCC {
    static INST: OnceLock<OpenCC> = OnceLock::new();
    INST.get_or_init(|| {
        OpenCC::from_config(BuiltinConfig::T2s).expect("Failed to init OpenCC T2s")
    })
}

fn build_auditor(tier1: &[String], tier2: &[String]) -> Auditor {
    let mut patterns = Vec::with_capacity(tier1.len() + tier2.len());
    let mut weights = Vec::with_capacity(tier1.len() + tier2.len());

    for term in tier1 {
        patterns.push(t2s().convert(term));
        weights.push(TIER1_WEIGHT);
    }
    for term in tier2 {
        patterns.push(t2s().convert(term));
        weights.push(TIER2_WEIGHT);
    }

    let ac = AhoCorasick::builder()
        .match_kind(MatchKind::Standard)
        .build(patterns.iter().map(|term| term.as_str()))
        .expect("Failed to build Content Auditor Aho-Corasick automaton");

    Auditor { ac, weights }
}

/// 載入並前處理詞庫：
/// - T2S 正規化
/// - 去重
/// - 排除單字詞
/// - Tier 2 排除與 Tier 1 重疊的詞
fn load_terms() -> (Vec<String>, Vec<String>) {
    let mut seen: HashSet<String> = HashSet::new();
    let mut tier1 = Vec::new();

    for line in TIER1_RAW.lines() {
        let normalized = t2s().convert(line.trim());
        let term = normalized.trim();
        if term.chars().count() < 2 {
            continue;
        }
        let term = term.to_string();
        if seen.insert(term.clone()) {
            tier1.push(term);
        }
    }

    let tier1_set: HashSet<String> = tier1.iter().cloned().collect();
    let mut tier2 = Vec::new();

    for line in TIER2_RAW.lines() {
        let normalized = t2s().convert(line.trim());
        let term = normalized.trim();
        if term.chars().count() < 2 {
            continue;
        }
        let term = term.to_string();
        if tier1_set.contains(&term) {
            continue;
        }
        if seen.insert(term.clone()) {
            tier2.push(term);
        }
    }

    (tier1, tier2)
}

fn auditor() -> &'static Auditor {
    static INST: OnceLock<Auditor> = OnceLock::new();
    INST.get_or_init(|| {
        let (tier1, tier2) = load_terms();
        build_auditor(&tier1, &tier2)
    })
}

fn is_han(c: char) -> bool {
    matches!(
        c,
        '\u{3400}'..='\u{4DBF}'
            | '\u{4E00}'..='\u{9FFF}'
            | '\u{F900}'..='\u{FAFF}'
            | '\u{20000}'..='\u{2FA1F}'
    )
}

fn is_fullwidth_alnum(c: char) -> bool {
    matches!(
        c,
        '\u{FF10}'..='\u{FF19}' | '\u{FF21}'..='\u{FF3A}' | '\u{FF41}'..='\u{FF5A}'
    )
}

fn is_effective_char(c: char) -> bool {
    is_han(c) || c.is_ascii_alphanumeric() || is_fullwidth_alnum(c)
}

fn effective_char_count(text: &str) -> i64 {
    text.chars().filter(|c| is_effective_char(*c)).count() as i64
}

fn analyze_with(auditor: &Auditor, content: &str) -> AdultContentStats {
    let normalized = t2s().convert(content);
    let mut total: i64 = 0;
    let mut adult: i64 = 0;
    let mut seen = vec![false; auditor.weights.len()];

    for line in normalized.lines() {
        let paragraph = line.trim();
        let chars = effective_char_count(paragraph);
        if chars == 0 {
            continue;
        }
        total += chars;

        // 太短的段落不判為成人段落，避免「嗯」「啊」等短句誤判；
        // 但仍計入分母。
        if chars < MIN_PARAGRAPH_EFFECTIVE_CHARS {
            continue;
        }

        seen.fill(false);
        for m in auditor.ac.find_overlapping_iter(paragraph) {
            let idx = m.pattern().as_usize();
            if idx < seen.len() {
                seen[idx] = true;
            }
        }

        let score: u32 = seen
            .iter()
            .enumerate()
            .filter(|(_, hit)| **hit)
            .map(|(idx, _)| auditor.weights[idx])
            .sum();

        if score >= ADULT_SCORE_THRESHOLD {
            adult += chars;
        }
    }

    let ratio = if total > 0 {
        (((adult as f64 / total as f64) * 100.0).round() as i64).clamp(0, 100)
    } else {
        0
    };

    AdultContentStats {
        adult_ratio: ratio,
        effective_char_count: total,
        adult_effective_char_count: adult,
    }
}

/// 計算章節內容的成人內容統計。
pub fn analyze(content: &str) -> AdultContentStats {
    analyze_with(auditor(), content)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn custom_auditor() -> Auditor {
        build_auditor(
            &["成人詞甲".to_string(), "成人詞乙".to_string()],
            &[
                "低詞丙".to_string(),
                "低詞丁".to_string(),
                "低詞戊".to_string(),
            ],
        )
    }

    #[test]
    fn effective_chars_exclude_whitespace_and_punctuation() {
        assert_eq!(effective_char_count("你好，世界！ABC 123"), 10);
        assert_eq!(effective_char_count("　\n\t！？"), 0);
        assert_eq!(effective_char_count("ＡＢＣ１２３"), 6);
    }

    #[test]
    fn tier1_hit_marks_paragraph_adult() {
        let auditor = custom_auditor();
        let stats = analyze_with(&auditor, "這是一段普通內容\n這裡有成人詞甲出現");
        assert!(stats.adult_ratio > 0);
        assert!(stats.adult_effective_char_count > 0);
        assert_eq!(stats.effective_char_count, 17);
    }

    #[test]
    fn single_tier2_hit_is_not_adult() {
        let auditor = custom_auditor();
        let stats = analyze_with(&auditor, "這裡有低詞丙出現");
        assert_eq!(stats.adult_ratio, 0);
        assert_eq!(stats.adult_effective_char_count, 0);
    }

    #[test]
    fn two_distinct_tier2_hits_mark_adult() {
        let auditor = custom_auditor();
        let stats = analyze_with(&auditor, "這裡有低詞丙和低詞丁出現");
        assert_eq!(stats.adult_ratio, 100);
        assert_eq!(
            stats.adult_effective_char_count,
            stats.effective_char_count
        );
    }

    #[test]
    fn short_paragraph_is_not_adult() {
        let auditor = custom_auditor();
        let stats = analyze_with(&auditor, "成人詞甲");
        assert_eq!(stats.adult_ratio, 0);
        assert_eq!(stats.effective_char_count, 4);
    }

    #[test]
    fn empty_content_returns_zero() {
        let stats = analyze("");
        assert_eq!(stats, AdultContentStats::default());
        assert_eq!(analyze("　\n！？").adult_ratio, 0);
    }

    #[test]
    fn traditional_content_matches_simplified_dictionary() {
        let auditor = build_auditor(&["成人词甲".to_string()], &[]);
        let stats = analyze_with(&auditor, "這裡有成人詞甲出現");
        assert!(stats.adult_ratio > 0);
    }

    #[test]
    fn loaded_dictionary_has_no_single_char_terms_and_no_overlap() {
        let (tier1, tier2) = load_terms();
        assert!(tier1.len() > 200);
        assert!(tier2.len() > 100);
        assert!(tier1.iter().all(|t| t.chars().count() >= 2));
        assert!(tier2.iter().all(|t| t.chars().count() >= 2));
        assert!(tier2.iter().all(|t| !tier1.contains(t)));
    }
}
