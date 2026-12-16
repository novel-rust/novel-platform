//! 去重索引 — mmap 上的 open-addressing hash 表
//!
//! 檔案格式詳見 `docs/STORAGE_DEDUP_AND_REBUILD.md` 第四節。
//!
//! 設計要點：
//! - 鍵為「壓縮後 block 的 xxh3-128」，值為 `(offset, length)`
//! - 直接 mmap，查找與寫入都不載入記憶體，常駐記憶體只取決於熱頁
//! - fastrange 定址（`(hash * capacity) >> 64`），容量不需為 2 的冪
//! - 線性探測；負載因子達 0.7 時 2× 擴容（寫 `.tmp` 後 rename）
//! - **可丟棄結構**：命中時上層仍會驗證實際位元組 hash，槽位撕裂不會導致讀錯

use memmap2::MmapMut;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

/// 單一槽位大小（位元組）
pub const SLOT_SIZE: usize = 32;
/// 標頭大小（位元組）
pub const HEADER_SIZE: usize = 64;

const MAGIC: [u8; 8] = *b"NVIDX\0\0\0";
const VERSION: u32 = 1;
const MIN_CAPACITY: u64 = 1024;
/// 負載因子：count * DENOM >= capacity * NUM 時擴容（7/10）
const LOAD_NUMERATOR: u64 = 7;
const LOAD_DENOMINATOR: u64 = 10;

/// 索引統計（供後台顯示）
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct IndexStats {
    pub capacity: u64,
    pub count: u64,
    pub file_size: u64,
}

impl IndexStats {
    /// 使用率（0.0 ~ 1.0）
    pub fn load_factor(&self) -> f64 {
        if self.capacity == 0 {
            0.0
        } else {
            self.count as f64 / self.capacity as f64
        }
    }
}

/// mmap 去重索引
pub struct DedupIndex {
    path: PathBuf,
    inner: RwLock<Inner>,
}

struct Inner {
    mmap: MmapMut,
    capacity: u64,
    count: u64,
}

impl DedupIndex {
    /// 開啟（不存在則建立）索引檔
    pub fn open(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        if !path.exists() {
            return Self::create_new(&path, MIN_CAPACITY);
        }

        let file = OpenOptions::new().read(true).write(true).open(&path)?;
        let len = file.metadata()?.len();

        // 空檔 / 損壞 / 版本不符 → 直接重建（索引可丟棄）
        if len < HEADER_SIZE as u64 {
            log::warn!(
                "dedup index {} too small ({} bytes), recreating",
                path.display(),
                len
            );
            drop(file);
            return Self::create_new(&path, MIN_CAPACITY);
        }

        let mmap = unsafe { MmapMut::map_mut(&file)? };
        let (version, capacity, count) = read_header(&mmap);
        let expected = HEADER_SIZE as u64 + capacity * SLOT_SIZE as u64;

        if version != VERSION || capacity < MIN_CAPACITY || len != expected {
            log::warn!(
                "dedup index {} is invalid (version={version}, capacity={capacity}, len={len}, expected={expected}), recreating",
                path.display()
            );
            drop(mmap);
            drop(file);
            return Self::create_new(&path, MIN_CAPACITY);
        }

        Ok(Self {
            path,
            inner: RwLock::new(Inner {
                mmap,
                capacity,
                count: count.min(capacity),
            }),
        })
    }

    /// 建立全新的索引檔（會覆蓋既有檔案）
    pub fn create_new(path: impl AsRef<Path>, capacity: u64) -> std::io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let capacity = capacity.max(MIN_CAPACITY);

        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)?;
        file.set_len(HEADER_SIZE as u64 + capacity * SLOT_SIZE as u64)?;
        let mut mmap = unsafe { MmapMut::map_mut(&file)? };
        write_header(&mut mmap, capacity, 0);
        mmap.flush()?;

        Ok(Self {
            path,
            inner: RwLock::new(Inner {
                mmap,
                capacity,
                count: 0,
            }),
        })
    }

    /// 查找 `hash` 對應的 `(offset, length)`
    pub fn lookup(&self, hash: u128) -> Option<(u64, u64)> {
        if hash == 0 {
            return None;
        }
        let inner = self.inner.read().ok()?;
        let mut idx = bucket(hash, inner.capacity);
        for _ in 0..inner.capacity {
            let (h, off, len) = read_slot(&inner.mmap, idx);
            if is_empty(h, off, len) {
                return None;
            }
            if h == hash {
                return Some((off, len));
            }
            idx = next_slot(idx, inner.capacity);
        }
        None
    }

    /// 插入或覆寫 `hash → (offset, length)`；必要時自動擴容
    pub fn insert(&self, hash: u128, offset: u64, length: u64) -> std::io::Result<()> {
        // hash == 0 保留給空槽
        let hash = if hash == 0 { 1 } else { hash };
        let mut inner = self
            .inner
            .write()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "index lock poisoned"))?;

        if (inner.count + 1) * LOAD_DENOMINATOR >= inner.capacity * LOAD_NUMERATOR {
            grow(&mut inner, &self.path)?;
        }

        let capacity = inner.capacity;
        insert_into(&mut inner.mmap, capacity, hash, offset, length);
        inner.count += 1;
        let count = inner.count;
        // 標頭只在同一個 page 上更新，不需要 fsync
        write_header(&mut inner.mmap, capacity, count);
        Ok(())
    }

    /// 將 mmap 髒頁刷回磁碟（重建結束時使用）
    pub fn sync(&self) -> std::io::Result<()> {
        let inner = self
            .inner
            .read()
            .map_err(|_| std::io::Error::new(std::io::ErrorKind::Other, "index lock poisoned"))?;
        inner.mmap.flush()
    }

    /// 索引統計
    pub fn stats(&self) -> IndexStats {
        let inner = match self.inner.read() {
            Ok(v) => v,
            Err(_) => return IndexStats::default(),
        };
        IndexStats {
            capacity: inner.capacity,
            count: inner.count,
            file_size: HEADER_SIZE as u64 + inner.capacity * SLOT_SIZE as u64,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

// ---------------------------------------------------------------------------
// 內部：序列化與探測
// ---------------------------------------------------------------------------

fn is_empty(hash: u128, offset: u64, length: u64) -> bool {
    hash == 0 && offset == 0 && length == 0
}

fn bucket(hash: u128, capacity: u64) -> usize {
    // fastrange：取低 64 bits，乘上容量後取高位，避免 128-bit 溢位
    let h = hash as u64;
    ((h as u128 * capacity as u128) >> 64) as usize
}

fn next_slot(idx: usize, capacity: u64) -> usize {
    if idx as u64 + 1 >= capacity {
        0
    } else {
        idx + 1
    }
}

fn slot_offset(idx: usize) -> usize {
    HEADER_SIZE + idx * SLOT_SIZE
}

fn read_slot(mmap: &MmapMut, idx: usize) -> (u128, u64, u64) {
    let start = slot_offset(idx);
    let bytes = &mmap[start..start + SLOT_SIZE];
    let hash = u128::from_le_bytes(bytes[0..16].try_into().unwrap());
    let offset = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
    let length = u64::from_le_bytes(bytes[24..32].try_into().unwrap());
    (hash, offset, length)
}

fn write_slot(mmap: &mut MmapMut, idx: usize, hash: u128, offset: u64, length: u64) {
    let start = slot_offset(idx);
    mmap[start..start + 16].copy_from_slice(&hash.to_le_bytes());
    mmap[start + 16..start + 24].copy_from_slice(&offset.to_le_bytes());
    mmap[start + 24..start + 32].copy_from_slice(&length.to_le_bytes());
}

fn insert_into(mmap: &mut MmapMut, capacity: u64, hash: u128, offset: u64, length: u64) {
    let mut idx = bucket(hash, capacity);
    for _ in 0..capacity {
        let (h, off, len) = read_slot(mmap, idx);
        if is_empty(h, off, len) {
            write_slot(mmap, idx, hash, offset, length);
            return;
        }
        if h == hash {
            write_slot(mmap, idx, hash, offset, length);
            return;
        }
        idx = next_slot(idx, capacity);
    }
    log::error!("dedup index is full (capacity={capacity}); record dropped");
}

fn write_header(mmap: &mut MmapMut, capacity: u64, count: u64) {
    mmap[0..8].copy_from_slice(&MAGIC);
    mmap[8..12].copy_from_slice(&VERSION.to_le_bytes());
    mmap[12..16].copy_from_slice(&(SLOT_SIZE as u32).to_le_bytes());
    mmap[16..24].copy_from_slice(&capacity.to_le_bytes());
    mmap[24..32].copy_from_slice(&count.to_le_bytes());
    mmap[32..40].copy_from_slice(&0u64.to_le_bytes());
    for b in &mut mmap[40..HEADER_SIZE] {
        *b = 0;
    }
}

fn read_header(mmap: &MmapMut) -> (u32, u64, u64) {
    let version = u32::from_le_bytes(mmap[8..12].try_into().unwrap());
    let capacity = u64::from_le_bytes(mmap[16..24].try_into().unwrap());
    let count = u64::from_le_bytes(mmap[24..32].try_into().unwrap());
    (version, capacity, count)
}

/// 2× 擴容：建立 `.tmp` → 重新雜湊所有槽位 → flush → rename → 重映射
fn grow(inner: &mut Inner, path: &Path) -> std::io::Result<()> {
    let target = (((inner.count as f64 / 0.7).ceil() as u64) + 1)
        .max(inner.capacity * 2)
        .max(MIN_CAPACITY);

    let tmp = tmp_path(path);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp)?;
    file.set_len(HEADER_SIZE as u64 + target * SLOT_SIZE as u64)?;
    let mut new_mmap = unsafe { MmapMut::map_mut(&file)? };

    for i in 0..inner.capacity as usize {
        let (h, off, len) = read_slot(&inner.mmap, i);
        if is_empty(h, off, len) {
            continue;
        }
        insert_into(&mut new_mmap, target, h, off, len);
    }
    write_header(&mut new_mmap, target, inner.count);
    new_mmap.flush()?;
    drop(new_mmap);
    drop(file);

    std::fs::rename(&tmp, path)?;

    let file = OpenOptions::new().read(true).write(true).open(path)?;
    let mmap = unsafe { MmapMut::map_mut(&file)? };
    inner.mmap = mmap;
    inner.capacity = target;
    log::info!(
        "dedup index grown: {} → {} slots ({})",
        inner.count,
        target,
        path.display()
    );
    Ok(())
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_os_string();
    s.push(".tmp");
    PathBuf::from(s)
}

/// 供重建流程使用：估算容納 `entries` 筆所需的槽位數
pub fn capacity_for(entries: u64) -> u64 {
    (((entries as f64 / 0.7).ceil() as u64) + 1).max(MIN_CAPACITY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "novel-idx-test-{}-{}-{}",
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

    #[test]
    fn insert_lookup_roundtrip() {
        let dir = temp_dir();
        let idx = DedupIndex::open(dir.join("book.idx")).unwrap();

        idx.insert(12345, 100, 200).unwrap();
        idx.insert(999, 300, 400).unwrap();

        assert_eq!(idx.lookup(12345), Some((100, 200)));
        assert_eq!(idx.lookup(999), Some((300, 400)));
        assert_eq!(idx.lookup(424242), None);
    }

    #[test]
    fn grows_beyond_load_factor() {
        let dir = temp_dir();
        let idx = DedupIndex::open(dir.join("book.idx")).unwrap();
        let capacity_before = idx.stats().capacity;

        for i in 0..5000u128 {
            idx.insert(i + 1, i as u64 * 10, 10).unwrap();
        }

        let stats = idx.stats();
        assert!(stats.capacity > capacity_before, "capacity should grow");
        assert_eq!(stats.count, 5000);
        for i in 0..5000u128 {
            assert_eq!(idx.lookup(i + 1), Some((i as u64 * 10, 10)));
        }

        // 重開後仍可讀（持久化）
        drop(idx);
        let reopened = DedupIndex::open(dir.join("book.idx")).unwrap();
        assert_eq!(reopened.lookup(1), Some((0, 10)));
        assert_eq!(reopened.lookup(5000), Some((49_990, 10)));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_is_recreated() {
        let dir = temp_dir();
        let path = dir.join("book.idx");
        std::fs::write(&path, b"not an index").unwrap();

        let idx = DedupIndex::open(&path).unwrap();
        assert_eq!(idx.lookup(1), None);
        idx.insert(7, 1, 2).unwrap();
        assert_eq!(idx.lookup(7), Some((1, 2)));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn zero_hash_is_normalized() {
        let dir = temp_dir();
        let idx = DedupIndex::open(dir.join("book.idx")).unwrap();
        idx.insert(0, 5, 6).unwrap();
        assert_eq!(idx.lookup(1), Some((5, 6)));
        assert_eq!(idx.lookup(0), None);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
