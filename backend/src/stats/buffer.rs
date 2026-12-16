//! 記憶體增量聚合器（`StatsBuffer`）
//!
//! 前台寫入先累積於記憶體，由背景刷盤協程批次落盤至 SQLite。
//! 以 `parking_lot::Mutex<HashMap>` 保護增量映射表，搭配原子計數器
//! 觸發「滿 500 筆提前刷盤」。

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use parking_lot::Mutex;
use serde::Serialize;

/// 累積滿此筆數時觸發提前刷盤。
pub const FLUSH_THRESHOLD: usize = 500;

/// 單本書尚未落盤的增量（收藏支援正負：+1 收藏、-1 取消）。
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StatDelta {
    pub views: i64,
    pub favs: i64,
    pub votes: i64,
}

/// 記憶體增量緩衝。
pub struct StatsBuffer {
    deltas: Mutex<HashMap<String, StatDelta>>,
    pending_ops: AtomicUsize,
}

impl Default for StatsBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl StatsBuffer {
    pub fn new() -> Self {
        Self {
            deltas: Mutex::new(HashMap::new()),
            pending_ops: AtomicUsize::new(0),
        }
    }

    /// 映射表是否為空（定時器空轉判斷，避免無謂喚醒磁碟）。
    pub fn is_empty(&self) -> bool {
        self.deltas.lock().is_empty()
    }

    /// 累加指定書籍的增量，回傳累計未落盤操作次數。
    pub fn add(&self, book_id: i32, delta: StatDelta) -> usize {
        let key = book_id.to_string();
        {
            let mut map = self.deltas.lock();
            let entry = map.entry(key).or_default();
            entry.views += delta.views;
            entry.favs += delta.favs;
            entry.votes += delta.votes;
        }
        self.pending_ops.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// 讀取指定書籍尚未落盤的增量（不修改）。
    pub fn get(&self, book_id: i32) -> StatDelta {
        self.deltas
            .lock()
            .get(&book_id.to_string())
            .copied()
            .unwrap_or_default()
    }

    /// 取得目前所有待落盤增量的快照（供後台檢視，不影響緩衝）。
    pub fn snapshot(&self) -> HashMap<String, StatDelta> {
        self.deltas.lock().clone()
    }

    /// 原子抽取全部增量並清空計數器，回傳被取走的映射表。
    ///
    /// 抽取在單一鎖內完成，避免落盤期間阻塞前台寫入。
    pub fn drain(&self) -> HashMap<String, StatDelta> {
        let mut map = self.deltas.lock();
        let taken = std::mem::take(&mut *map);
        self.pending_ops.store(0, Ordering::Relaxed);
        taken
    }

    /// 落盤失敗時把未寫入的增量合併回緩衝，防止數據遺失。
    pub fn merge_back(&self, deltas: HashMap<String, StatDelta>) {
        let mut map = self.deltas.lock();
        for (key, value) in deltas {
            let entry = map.entry(key).or_default();
            entry.views += value.views;
            entry.favs += value.favs;
            entry.votes += value.votes;
        }
    }

    /// 目前未落盤操作次數。
    pub fn pending_ops(&self) -> usize {
        self.pending_ops.load(Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_and_get_accumulate() {
        let buf = StatsBuffer::new();
        buf.add(1, StatDelta { views: 1, ..Default::default() });
        buf.add(1, StatDelta { views: 2, favs: 1, votes: 0 });
        let d = buf.get(1);
        assert_eq!(d.views, 3);
        assert_eq!(d.favs, 1);
        assert_eq!(d.votes, 0);
        assert_eq!(buf.pending_ops(), 2);
    }

    #[test]
    fn negative_fav_is_supported() {
        let buf = StatsBuffer::new();
        buf.add(1, StatDelta { favs: -1, ..Default::default() });
        assert_eq!(buf.get(1).favs, -1);
    }

    #[test]
    fn drain_empties_and_clears_counter() {
        let buf = StatsBuffer::new();
        buf.add(1, StatDelta { votes: 1, ..Default::default() });
        buf.add(2, StatDelta { views: 5, ..Default::default() });
        let taken = buf.drain();
        assert_eq!(taken.len(), 2);
        assert!(buf.is_empty());
        assert_eq!(buf.pending_ops(), 0);
        assert_eq!(buf.get(1), StatDelta::default());
    }

    #[test]
    fn merge_back_restores_deltas() {
        let buf = StatsBuffer::new();
        let mut taken = HashMap::new();
        taken.insert("1".to_string(), StatDelta { views: 3, ..Default::default() });
        buf.merge_back(taken);
        assert_eq!(buf.get(1).views, 3);
        assert!(!buf.is_empty());
    }

    #[test]
    fn threshold_reached() {
        let buf = StatsBuffer::new();
        let mut last = 0;
        for _ in 0..FLUSH_THRESHOLD {
            last = buf.add(1, StatDelta { views: 1, ..Default::default() });
        }
        assert_eq!(last, FLUSH_THRESHOLD);
    }
}
