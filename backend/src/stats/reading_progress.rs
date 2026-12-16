//! 會員閱讀進度的記憶體緩衝。
//!
//! 登入會員閱讀章節時，進度先寫入此記憶體緩衝（同一 user+book 只保留最新值），
//! 由背景刷盤協程（與書籍統計共用 120 秒週期）批量 upsert 至 `reading_history`。
//! 遊客不寫後端，維持前端 localStorage 記錄。

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use parking_lot::Mutex;
use serde::Serialize;

/// 待落盤的閱讀進度。
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ReadingProgress {
    pub chapter_num: i32,
    pub progress: i32,
    /// Unix 秒，用於合併時保留較新值。
    #[serde(skip_serializing)]
    pub updated_at: i64,
}

/// 累積滿此筆數時觸發提前刷盤。
pub const PROGRESS_FLUSH_THRESHOLD: usize = 200;

/// 閱讀進度記憶體緩衝。
pub struct ReadingProgressBuffer {
    pending: Mutex<HashMap<(i32, i32), ReadingProgress>>,
    pending_ops: AtomicUsize,
}

impl Default for ReadingProgressBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl ReadingProgressBuffer {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            pending_ops: AtomicUsize::new(0),
        }
    }

    /// 緩衝是否為空（定時器空轉判斷）。
    pub fn is_empty(&self) -> bool {
        self.pending.lock().is_empty()
    }

    /// 記錄會員閱讀進度（同一 user+book 覆蓋為最新值），回傳累計未落盤操作次數。
    pub fn record(
        &self,
        user_id: i32,
        book_id: i32,
        chapter_num: i32,
        progress: i32,
        updated_at: i64,
    ) -> usize {
        let mut map = self.pending.lock();
        map.insert(
            (user_id, book_id),
            ReadingProgress {
                chapter_num,
                progress: progress.clamp(0, 100),
                updated_at,
            },
        );
        drop(map);
        self.pending_ops.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// 原子抽取全部待落盤進度並清空計數器。
    pub fn drain(&self) -> HashMap<(i32, i32), ReadingProgress> {
        let mut map = self.pending.lock();
        let taken = std::mem::take(&mut *map);
        self.pending_ops.store(0, Ordering::Relaxed);
        taken
    }

    /// 取得目前所有待落盤進度的快照（供後台檢視，不影響緩衝）。
    pub fn snapshot(&self) -> HashMap<(i32, i32), ReadingProgress> {
        self.pending.lock().clone()
    }

    /// 落盤失敗時合併回緩衝；同一 key 保留 `updated_at` 較新者。
    pub fn merge_back(&self, drained: HashMap<(i32, i32), ReadingProgress>) {
        let mut map = self.pending.lock();
        for (key, value) in drained {
            match map.get(&key) {
                Some(existing) if existing.updated_at >= value.updated_at => {}
                _ => {
                    map.insert(key, value);
                }
            }
        }
    }

    pub fn pending_ops(&self) -> usize {
        self.pending_ops.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_keeps_latest_per_user_book() {
        let buf = ReadingProgressBuffer::new();
        buf.record(1, 10, 3, 30, 100);
        buf.record(1, 10, 5, 50, 200);
        let d = buf.drain();
        assert_eq!(d.len(), 1);
        let p = d.get(&(1, 10)).unwrap();
        assert_eq!(p.chapter_num, 5);
        assert_eq!(p.progress, 50);
    }

    #[test]
    fn merge_back_keeps_newer_value() {
        let buf = ReadingProgressBuffer::new();
        // drain 出來的舊值
        let mut drained = HashMap::new();
        drained.insert(
            (1, 10),
            ReadingProgress { chapter_num: 3, progress: 30, updated_at: 100 },
        );
        // drain 之後 buffer 又收到較新值
        buf.record(1, 10, 7, 70, 300);
        buf.merge_back(drained);
        let d = buf.drain();
        let p = d.get(&(1, 10)).unwrap();
        assert_eq!(p.chapter_num, 7);
    }

    #[test]
    fn progress_is_clamped() {
        let buf = ReadingProgressBuffer::new();
        buf.record(1, 10, 1, 150, 0);
        let d = buf.drain();
        assert_eq!(d.get(&(1, 10)).unwrap().progress, 100);
    }
}
