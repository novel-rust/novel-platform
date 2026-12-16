//! 小說文本儲存引擎
//!
//! 對應藍圖文檔：
//! - 海量本文：`.idx` (去重索引) + `.dat` (zstd 壓縮塊)。
//!
//! ## 檔案佈局
//!
//! | 檔案 | 說明 |
//! |------|------|
//! | `data/novel_storage/book.dat` | zstd 壓縮後的章節內容連續存放（append-only） |
//! | `data/novel_storage/book.idx` | 去重索引：內容 hash → (offset, length)，見 [`index`] |
//! | `data/zstd_dict.bin` | zstd 專屬壓縮字典 |
//!
//! ## 一致性
//!
//! - SQLite `chapters.content_offset` / `content_length` 仍是讀取路徑的唯一權威。
//! - `book.idx` 是可丟棄的加速結構：命中時仍會驗證實際位元組的 hash，
//!   因此索引損壞或遺失不會導致讀錯，只會失去一次去重機會。
//! - 寫入與重建共用一把非同步讀寫閘門（[`tokio::sync::RwLock`]）：
//!   重建期間讀取會短暫等待，確保 offset 切換不會被觀察到中間狀態。

pub mod index;
pub mod rebuild;

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use memmap2::{Mmap, MmapOptions};
use zstd::stream::read::Decoder;

use crate::storage::index::{DedupIndex, IndexStats};

pub use rebuild::{RebuildState, RebuildStats, RebuildStatus};

/// 內容 hash（對壓縮後 block 計算）
pub fn content_hash(bytes: &[u8]) -> u128 {
    xxhash_rust::xxh3::xxh3_128(bytes)
}

/// 去重寫入結果
#[derive(Debug, Clone, Copy)]
pub struct AppendOutcome {
    pub offset: i64,
    pub length: i64,
    /// 命中既有資料塊，未寫入新位元組
    pub deduped: bool,
}

/// 小說文本儲存引擎
pub struct NovelStorage {
    /// H-03：以 RwLock 包裝 mmap，append 後可原地重映射，同進程即可讀新資料。
    mmap_data: std::sync::RwLock<Mmap>,
    zstd_dict: Vec<u8>,
    dat_path: PathBuf,
    idx_path: PathBuf,
    /// 去重索引（重建時整份替換）
    index: std::sync::RwLock<Arc<DedupIndex>>,
    /// 儲存閘門：append / rebuild 取 write，read 取 read
    pub(crate) gate: tokio::sync::RwLock<()>,
    append_total: AtomicU64,
    dedup_hits: AtomicU64,
}

impl NovelStorage {
    /// 建立新的 `NovelStorage` 實例。
    ///
    /// # 參數
    /// - `dat_path`: `.dat` 壓縮資料檔案路徑
    /// - `dict_path`: zstd 專屬壓縮詞典路徑
    /// - `idx_path`: 去重索引路徑（不存在時自動建立）
    pub fn new(
        dat_path: &str,
        dict_path: &str,
        idx_path: &str,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let file = File::open(dat_path)?;
        let mmap_data = unsafe { MmapOptions::new().map(&file)? };
        let mut dict_file = File::open(dict_path)?;
        let mut zstd_dict = Vec::new();
        dict_file.read_to_end(&mut zstd_dict)?;
        let index = Arc::new(DedupIndex::open(idx_path)?);

        Ok(Self {
            mmap_data: std::sync::RwLock::new(mmap_data),
            zstd_dict,
            dat_path: PathBuf::from(dat_path),
            idx_path: PathBuf::from(idx_path),
            index: std::sync::RwLock::new(index),
            gate: tokio::sync::RwLock::new(()),
            append_total: AtomicU64::new(0),
            dedup_hits: AtomicU64::new(0),
        })
    }

    pub fn dat_path(&self) -> &Path {
        &self.dat_path
    }

    pub fn idx_path(&self) -> &Path {
        &self.idx_path
    }

    /// `.dat` 檔案目前大小（位元組）
    pub fn dat_len(&self) -> u64 {
        std::fs::metadata(&self.dat_path)
            .map(|m| m.len())
            .unwrap_or(0)
    }

    /// 去重索引統計
    pub fn index_stats(&self) -> IndexStats {
        self.current_index().stats()
    }

    /// 執行期累計：`(append 次數, 去重命中次數)`
    pub fn dedup_counters(&self) -> (u64, u64) {
        (
            self.append_total.load(Ordering::Relaxed),
            self.dedup_hits.load(Ordering::Relaxed),
        )
    }

    fn current_index(&self) -> Arc<DedupIndex> {
        match self.index.read() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    /// 替換索引（重建流程在持有閘門 write 時呼叫）
    pub(crate) fn replace_index(&self, new_index: Arc<DedupIndex>) {
        match self.index.write() {
            Ok(mut guard) => *guard = new_index,
            Err(poisoned) => *poisoned.into_inner() = new_index,
        }
    }

    /// 讀取章節內容（會等待重建完成）
    pub async fn read_chapter(
        &self,
        offset: usize,
        length: usize,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let _guard = self.gate.read().await;
        self.read_chapter_sync(offset, length)
    }

    /// 同步讀取（測試與重建流程內部使用，不取閘門）
    pub fn read_chapter_sync(
        &self,
        offset: usize,
        length: usize,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let mmap = self
            .mmap_data
            .read()
            .map_err(|e| format!("mmap read lock poisoned: {e}"))?;
        if offset + length > mmap.len() {
            return Err(format!(
                "offset+length ({}) exceeds mmap data len ({})",
                offset + length,
                mmap.len()
            )
            .into());
        }
        self.decompress(&mmap[offset..offset + length])
    }

    /// 去重寫入章節內容（唯一對外寫入入口）
    pub async fn append_chapter_dedup(
        &self,
        content: &str,
    ) -> Result<AppendOutcome, Box<dyn std::error::Error + Send + Sync>> {
        let compressed = self.compress(content)?;
        let hash = content_hash(&compressed);
        let _guard = self.gate.write().await;
        self.append_compressed(compressed, hash)
    }

    /// 同步去重寫入（測試用，不取閘門）
    pub fn append_chapter_sync(
        &self,
        content: &str,
    ) -> Result<AppendOutcome, Box<dyn std::error::Error + Send + Sync>> {
        let compressed = self.compress(content)?;
        let hash = content_hash(&compressed);
        self.append_compressed(compressed, hash)
    }

    /// 需要持有閘門才能呼叫
    fn append_compressed(
        &self,
        compressed: Vec<u8>,
        hash: u128,
    ) -> Result<AppendOutcome, Box<dyn std::error::Error + Send + Sync>> {
        let index = self.current_index();

        // 1. 命中索引且實際位元組 hash 相符 → 直接重用，不寫檔
        if let Some((offset, length)) = index.lookup(hash) {
            if self.block_hash(offset, length) == Some(hash) {
                self.dedup_hits.fetch_add(1, Ordering::Relaxed);
                return Ok(AppendOutcome {
                    offset: offset as i64,
                    length: length as i64,
                    deduped: true,
                });
            }
            // 索引過期 / 檔案被改寫：視為 miss，稍後覆寫該槽
            log::warn!("dedup index hit but bytes mismatch (offset={offset}, length={length}); overwriting");
        }

        // 2. 追加到 .dat
        let (offset, length) = self.append_bytes(&compressed)?;

        // 3. 寫入索引（失敗不影響資料正確性）
        if let Err(e) = index.insert(hash, offset as u64, length as u64) {
            log::error!("dedup index insert failed: {e}");
        }
        self.append_total.fetch_add(1, Ordering::Relaxed);

        Ok(AppendOutcome {
            offset,
            length,
            deduped: false,
        })
    }

    /// 追加壓縮位元組並重映射 mmap
    fn append_bytes(
        &self,
        compressed: &[u8],
    ) -> Result<(i64, i64), Box<dyn std::error::Error + Send + Sync>> {
        use std::io::Write;

        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.dat_path)?;
        let offset = file.metadata()?.len() as i64;
        file.write_all(compressed)?;
        file.flush()?;
        drop(file);

        // H-03：檔案已增長，重映射 mmap 使新資料同進程可讀
        self.remap()?;

        Ok((offset, compressed.len() as i64))
    }

    /// 重新映射 `.dat`
    pub(crate) fn remap(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let file = File::open(&self.dat_path)?;
        let new_mmap = unsafe { MmapOptions::new().map(&file)? };
        *self
            .mmap_data
            .write()
            .map_err(|e| format!("mmap write lock poisoned: {e}"))? = new_mmap;
        Ok(())
    }

    /// 計算 `.dat` 指定區段的內容 hash（越界回傳 None）
    fn block_hash(&self, offset: u64, length: u64) -> Option<u128> {
        let mmap = self.mmap_data.read().ok()?;
        let (offset, length) = (offset as usize, length as usize);
        if offset.checked_add(length)? > mmap.len() {
            return None;
        }
        Some(content_hash(&mmap[offset..offset + length]))
    }

    /// 取得 `.dat` 指定區段的原始壓縮位元組（重建用；呼叫端需自行確保不越界）
    pub(crate) fn block_bytes(&self, offset: u64, length: u64) -> Option<Vec<u8>> {
        let mmap = self.mmap_data.read().ok()?;
        let (offset, length) = (offset as usize, length as usize);
        if offset.checked_add(length)? > mmap.len() {
            return None;
        }
        Some(mmap[offset..offset + length].to_vec())
    }

    /// 解壓位元組為 UTF-8 字串
    pub(crate) fn decompress(
        &self,
        compressed: &[u8],
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        // H-01：有專屬字典時以字典解壓；無字典（空檔）時退回無字典解壓。
        // 字典未被使用的舊幀（frame 未標記 dictID）仍可被帶字典的解碼器正確解出。
        let mut decoder = if self.zstd_dict.is_empty() {
            Decoder::with_buffer(compressed)
                .map_err(|e| format!("zstd decoder init failed: {e}"))?
        } else {
            Decoder::with_dictionary(compressed, &self.zstd_dict)
                .map_err(|e| format!("zstd decoder init failed: {e}"))?
        };
        let mut decompressed = Vec::new();
        decoder
            .read_to_end(&mut decompressed)
            .map_err(|e| format!("zstd decompress failed: {e}"))?;
        String::from_utf8(decompressed).map_err(|e| format!("invalid UTF-8: {e}").into())
    }

    /// 壓縮章節內容（H-02：與讀取端使用同一字典）
    pub(crate) fn compress(
        &self,
        content: &str,
    ) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
        use std::io::Write;

        if self.zstd_dict.is_empty() {
            log::warn!("zstd dictionary is empty, falling back to no-dictionary compression");
            zstd::bulk::compress(content.as_bytes(), 3)
                .map_err(|e| format!("zstd compress failed: {e}").into())
        } else {
            let mut encoder =
                zstd::stream::write::Encoder::with_dictionary(Vec::new(), 3, &self.zstd_dict)
                    .map_err(|e| format!("zstd encoder init failed: {e}"))?;
            encoder
                .write_all(content.as_bytes())
                .map_err(|e| format!("zstd compress failed: {e}"))?;
            encoder
                .finish()
                .map_err(|e| format!("zstd compress failed: {e}").into())
        }
    }
}

#[cfg(test)]
mod storage_tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "novel-storage-{tag}-{}-{}-{}",
            std::process::id(),
            n,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn temp_storage(dir: &Path, dict: &[u8]) -> NovelStorage {
        let dict_path = dir.join("dict.bin");
        let dat_path = dir.join("book.dat");
        let idx_path = dir.join("book.idx");
        std::fs::write(&dict_path, dict).unwrap();
        if !dat_path.exists() {
            std::fs::write(&dat_path, b"").unwrap();
        }
        NovelStorage::new(
            dat_path.to_str().unwrap(),
            dict_path.to_str().unwrap(),
            idx_path.to_str().unwrap(),
        )
        .unwrap()
    }

    /// H-01：以字典壓縮的資料可由同字典解壓回原文；無字典舊資料仍可讀。
    #[test]
    fn test_read_chapter_with_dictionary() {
        use std::io::Write as _;
        use zstd::stream::write::Encoder;

        let dir = temp_dir("dict");
        let dict_content = "第一章 楓之谷\n這是一個小說章節。".repeat(50);
        std::fs::write(dir.join("dict.bin"), &dict_content).unwrap();

        let chapter_text = "第一章 楓之谷\n這是一個小說章節，內容與字典高度重合，字典壓縮應可省下不少位元組。";
        let mut encoder = Encoder::with_dictionary(Vec::new(), 3, dict_content.as_bytes()).unwrap();
        encoder.write_all(chapter_text.as_bytes()).unwrap();
        let compressed_with_dict = encoder.finish().unwrap();
        let compressed_plain = zstd::bulk::compress(chapter_text.as_bytes(), 3).unwrap();

        let mut dat = compressed_with_dict.clone();
        dat.extend_from_slice(&compressed_plain);
        std::fs::write(dir.join("book.dat"), &dat).unwrap();

        let storage = temp_storage(&dir, &dict_content.as_bytes());
        assert_eq!(
            storage
                .read_chapter_sync(0, compressed_with_dict.len())
                .unwrap(),
            chapter_text
        );
        assert_eq!(
            storage
                .read_chapter_sync(compressed_with_dict.len(), compressed_plain.len())
                .unwrap(),
            chapter_text
        );

        // 空字典檔：無字典資料仍可讀
        let storage2 = temp_storage(&dir, b"");
        assert_eq!(
            storage2
                .read_chapter_sync(compressed_with_dict.len(), compressed_plain.len())
                .unwrap(),
            chapter_text
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H-03：append 後不重啟即可同進程讀回。
    #[test]
    fn test_append_then_read_same_process() {
        let dir = temp_dir("sameproc");
        let storage = temp_storage(&dir, b"");
        let content = "同進程讀取驗證內容";
        let outcome = storage.append_chapter_sync(content).unwrap();
        assert!(!outcome.deduped);
        assert_eq!(
            storage
                .read_chapter_sync(outcome.offset as usize, outcome.length as usize)
                .unwrap(),
            content
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H-02：append（字典壓縮）→ 重開後讀取往返一致；空字典退回無字典不崩潰。
    #[test]
    fn test_append_chapter_dictionary_roundtrip() {
        let dir = temp_dir("append");
        let dict_content = "第二章 測試\n字典壓縮寫入驗證。".repeat(50);
        let content = "第二章 測試\n字典壓縮寫入驗證，append 後重開應可讀回原文。";

        let storage = temp_storage(&dir, dict_content.as_bytes());
        let outcome = storage.append_chapter_sync(content).unwrap();
        let reopened = temp_storage(&dir, dict_content.as_bytes());
        assert_eq!(
            reopened
                .read_chapter_sync(outcome.offset as usize, outcome.length as usize)
                .unwrap(),
            content
        );
        drop(storage);
        drop(reopened);

        let storage_plain = temp_storage(&dir, b"");
        let outcome2 = storage_plain.append_chapter_sync(content).unwrap();
        let reopened2 = temp_storage(&dir, b"");
        assert_eq!(
            reopened2
                .read_chapter_sync(outcome2.offset as usize, outcome2.length as usize)
                .unwrap(),
            content
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 相同內容重複寫入 → 第二次不再寫檔
    #[test]
    fn test_dedup_skips_duplicate_write() {
        let dir = temp_dir("dedup");
        let storage = temp_storage(&dir, b"");
        let content = "重複章節內容測試";

        let first = storage.append_chapter_sync(content).unwrap();
        let size_after_first = storage.dat_len();
        let second = storage.append_chapter_sync(content).unwrap();

        assert!(!first.deduped);
        assert!(second.deduped);
        assert_eq!(first.offset, second.offset);
        assert_eq!(first.length, second.length);
        assert_eq!(storage.dat_len(), size_after_first);
        assert_eq!(storage.dedup_counters(), (1, 1));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 不同內容 → 各自寫入
    #[test]
    fn test_dedup_different_content_writes() {
        let dir = temp_dir("dedup2");
        let storage = temp_storage(&dir, b"");
        let a = storage.append_chapter_sync("第一章 內容 A").unwrap();
        let b = storage.append_chapter_sync("第一章 內容 B").unwrap();
        assert!(!a.deduped && !b.deduped);
        assert_ne!(a.offset, b.offset);
        assert_eq!(storage.dedup_counters(), (2, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 索引遺失後（模擬 SQLite 記錄丟失）重新開啟 → 可透過 .idx 命中
    #[test]
    fn test_dedup_survives_storage_reopen() {
        let dir = temp_dir("dedup3");
        let content = "跨重啟去重測試";
        let first = {
            let storage = temp_storage(&dir, b"");
            storage.append_chapter_sync(content).unwrap()
        };
        let reopened = temp_storage(&dir, b"");
        let second = reopened.append_chapter_sync(content).unwrap();
        assert!(second.deduped);
        assert_eq!(first.offset, second.offset);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
