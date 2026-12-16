//! 臺灣本地化引擎 — 基於 ferrous-opencc（純 Rust，零 C 依賴）
//!
//! 兩段式轉換：t2s 歸一化 → s2twp 臺灣正體與慣用詞彙替換。
//! 字典經 ferrous-opencc build.rs 編譯後嵌入二進制，運行時無外部字典檔依賴。

use std::sync::Arc;

use ferrous_opencc::{OpenCC, config::BuiltinConfig};

/// 全域共享的繁簡與臺灣詞彙本地化引擎（Thread-Safe）
#[derive(Clone)]
pub struct TwLocalizer {
    t2s: Arc<OpenCC>,
    s2twp: Arc<OpenCC>,
}

impl TwLocalizer {
    pub fn new() -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let t2s = OpenCC::from_config(BuiltinConfig::T2s)
            .map_err(|e| format!("Failed to init OpenCC T2S: {e}"))?;
        let s2twp = OpenCC::from_config(BuiltinConfig::S2twp)
            .map_err(|e| format!("Failed to init OpenCC S2TWP: {e}"))?;

        Ok(Self {
            t2s: Arc::new(t2s),
            s2twp: Arc::new(s2twp),
        })
    }

    /// 無論輸入為簡體或偽繁體，一律執行歸一化並轉換為臺灣正體。
    /// 兩段式：先 t2s 歸一，再 s2twp 轉臺灣正體詞彙。
    pub fn convert_to_tw(&self, text: &str) -> String {
        let normalized = self.t2s.convert(text);
        self.s2twp.convert(&normalized)
    }
}

impl Default for TwLocalizer {
    fn default() -> Self {
        Self::new().expect("Failed to initialize TwLocalizer")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_s2twp_vocabulary_conversion() {
        let localizer = TwLocalizer::new().unwrap();
        // 簡體應轉為繁體（驗證 s2twp 轉換確實發生）
        let result = localizer.convert_to_tw("这个软件的鼠标视频质量");
        assert_eq!(result, "這個軟體的滑鼠影片質量");
        assert!(!result.contains("软件"));
        assert!(!result.contains("鼠标"));
    }

    #[test]
    fn test_t2s_then_s2twp_pipeline() {
        let localizer = TwLocalizer::new().unwrap();
        // 簡體應轉為繁體（驗證 t2s → s2twp 管線）
        let result = localizer.convert_to_tw("程序运行在内存中");
        assert_eq!(result, "程式執行在記憶體中");
        assert!(!result.contains("程序"));
        assert!(!result.contains("运行"));
        assert!(!result.contains("内存"));
    }
}
