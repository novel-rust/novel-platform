//! `book.dat` 重建（compaction + 去重索引重建）
//!
//! 流程與一致性設計詳見 `docs/STORAGE_DEDUP_AND_REBUILD.md` 第七節。
//!
//! 摘要：
//! 1. 持有儲存閘門 write，串流掃描 `chapters`（`content_length > 0`）
//! 2. 逐塊讀取 → 解壓驗證 → hash → 寫入 `book.dat.rebuild`；相同 hash 重用 offset
//! 3. 產生 `book.idx.rebuild` 與章節對照檔 `book.map.tmp`
//! 4. 寫 journal → rename 舊檔 → 換上新檔 → 重映射 mmap、替換索引
//! 5. 單一 SQLite 交易更新 offset/length → journal 標記 committed → 清理
//!
//! 崩潰恢復：啟動時 [`recover_interrupted_rebuild`] 依 journal 決定回滾或前滾。

use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use super::index::{capacity_for, DedupIndex};
use super::{content_hash, NovelStorage};

const PHASE_PREPARING: u8 = 1;
const PHASE_REBUILDING: u8 = 2;
const PHASE_SWAPPING: u8 = 3;
const PHASE_UPDATING: u8 = 4;
const PHASE_DONE: u8 = 5;
const PHASE_FAILED: u8 = 6;

/// 每批從 SQLite 讀取的章節數
const SCAN_BATCH: i64 = 2_000;
/// 對照檔單筆記錄大小：`id(i64) + offset(u64) + length(u64)`
const MAP_RECORD_SIZE: usize = 24;
/// 進度回報間隔（章節數）
const PROGRESS_EVERY: u64 = 256;

fn phase_name(phase: u8) -> &'static str {
    match phase {
        PHASE_PREPARING => "preparing",
        PHASE_REBUILDING => "rebuilding",
        PHASE_SWAPPING => "swapping",
        PHASE_UPDATING => "updating",
        PHASE_DONE => "done",
        PHASE_FAILED => "failed",
        _ => "idle",
    }
}

/// 一次重建的結果統計
#[derive(Debug, Clone, Serialize)]
pub struct RebuildStats {
    pub chapters: u64,
    pub unique_blocks: u64,
    pub duplicate_refs: u64,
    pub invalid_chapters: u64,
    pub old_size: u64,
    pub new_size: u64,
    /// 正數代表節省位元組
    pub saved_bytes: i64,
    pub duration_ms: u64,
    pub keep_backup: bool,
    pub backup_path: Option<String>,
    pub finished_at: String,
}

/// 重建狀態（供背景任務與進度輪詢共用）
#[derive(Default)]
pub struct RebuildState {
    running: AtomicBool,
    phase: AtomicU8,
    processed: AtomicU64,
    total: AtomicU64,
    error: RwLock<Option<String>>,
    last: RwLock<Option<RebuildStats>>,
    last_started_at: RwLock<Option<String>>,
}

/// 進度輪詢回應
#[derive(Debug, Clone, Serialize)]
pub struct RebuildStatus {
    pub running: bool,
    pub phase: String,
    pub processed: u64,
    pub total: u64,
    pub error: Option<String>,
    pub last: Option<RebuildStats>,
    pub last_started_at: Option<String>,
}

impl RebuildState {
    /// 嘗試佔用「重建中」旗標；已在執行時回 `false`
    pub fn try_begin(&self) -> bool {
        if self
            .running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return false;
        }
        self.phase.store(PHASE_PREPARING, Ordering::SeqCst);
        self.processed.store(0, Ordering::SeqCst);
        self.total.store(0, Ordering::SeqCst);
        if let Ok(mut err) = self.error.write() {
            *err = None;
        }
        if let Ok(mut started) = self.last_started_at.write() {
            *started = Some(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
        }
        true
    }

    fn set_phase(&self, phase: u8) {
        self.phase.store(phase, Ordering::SeqCst);
    }

    fn set_total(&self, total: u64) {
        self.total.store(total, Ordering::SeqCst);
    }

    fn set_processed(&self, processed: u64) {
        self.processed.store(processed, Ordering::SeqCst);
    }

    fn finish_ok(&self, stats: RebuildStats) {
        if let Ok(mut last) = self.last.write() {
            *last = Some(stats);
        }
        self.set_phase(PHASE_DONE);
        self.running.store(false, Ordering::SeqCst);
    }

    /// 標記失敗並記錄錯誤訊息（背景任務結束時呼叫）
    pub fn finish_err(&self, message: String) {
        if let Ok(mut err) = self.error.write() {
            *err = Some(message);
        }
        self.set_phase(PHASE_FAILED);
        self.running.store(false, Ordering::SeqCst);
    }

    pub fn status(&self) -> RebuildStatus {
        RebuildStatus {
            running: self.running.load(Ordering::SeqCst),
            phase: phase_name(self.phase.load(Ordering::SeqCst)).to_string(),
            processed: self.processed.load(Ordering::SeqCst),
            total: self.total.load(Ordering::SeqCst),
            error: self.error.read().ok().and_then(|e| e.clone()),
            last: self.last.read().ok().and_then(|l| l.clone()),
            last_started_at: self.last_started_at.read().ok().and_then(|s| s.clone()),
        }
    }
}

struct RebuildPaths {
    dat_path: PathBuf,
    idx_path: PathBuf,
    new_dat: PathBuf,
    new_idx: PathBuf,
    map_path: PathBuf,
    journal_path: PathBuf,
    old_dat: PathBuf,
    old_idx: PathBuf,
}

impl RebuildPaths {
    fn new(dat_path: &Path, idx_path: &Path) -> Result<Self, String> {
        let dir = dat_path
            .parent()
            .ok_or_else(|| "invalid book.dat path".to_string())?
            .to_path_buf();
        let ts = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
        Ok(Self {
            dat_path: dat_path.to_path_buf(),
            idx_path: idx_path.to_path_buf(),
            new_dat: dir.join("book.dat.rebuild"),
            new_idx: dir.join("book.idx.rebuild"),
            map_path: dir.join("book.map.tmp"),
            journal_path: dir.join("rebuild.journal"),
            old_dat: dir.join(format!("book.dat.old-{ts}")),
            old_idx: dir.join(format!("book.idx.old-{ts}")),
        })
    }
}

/// 執行重建（呼叫端需先以 [`RebuildState::try_begin`] 取得執行權）
pub async fn rebuild_storage(
    storage: &NovelStorage,
    db: &SqlitePool,
    keep_backup: bool,
    state: Arc<RebuildState>,
) -> Result<RebuildStats, String> {
    let started = Instant::now();
    let paths = RebuildPaths::new(storage.dat_path(), storage.idx_path())?;

    // 清掉上次失敗殘留的暫存檔
    let _ = std::fs::remove_file(&paths.new_dat);
    let _ = std::fs::remove_file(&paths.new_idx);
    let _ = std::fs::remove_file(&paths.map_path);

    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM chapters WHERE content_length > 0")
        .fetch_one(db)
        .await
        .map_err(|e| format!("count chapters failed: {e}"))?;
    state.set_total(total.max(0) as u64);

    // 建立索引與對照檔（在取閘門前完成，避免延長封鎖時間）
    let new_index = DedupIndex::create_new(&paths.new_idx, capacity_for(total.max(0) as u64))
        .map_err(|e| format!("create rebuild index failed: {e}"))?;
    let new_dat_file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&paths.new_dat)
        .map_err(|e| format!("create rebuild dat failed: {e}"))?;
    let map_file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&paths.map_path)
        .map_err(|e| format!("create rebuild map failed: {e}"))?;

    // 重建期間封鎖所有讀寫
    let _gate = storage.gate.write().await;

    let old_size = storage.dat_len();
    let mut dat_writer = BufWriter::with_capacity(1 << 20, new_dat_file);
    let mut map_writer = BufWriter::with_capacity(1 << 20, map_file);

    let mut new_offset: u64 = 0;
    let mut unique_blocks: u64 = 0;
    let mut invalid_chapters: u64 = 0;
    let mut processed: u64 = 0;
    let mut last_id: i64 = 0;

    let outcome: Result<(), String> = async {
        state.set_phase(PHASE_REBUILDING);

        loop {
            let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
                "SELECT id, content_offset, content_length FROM chapters \
                 WHERE id > ?1 AND content_length > 0 ORDER BY id LIMIT ?2",
            )
            .bind(last_id)
            .bind(SCAN_BATCH)
            .fetch_all(db)
            .await
            .map_err(|e| format!("scan chapters failed: {e}"))?;

            if rows.is_empty() {
                break;
            }

            for (id, old_offset, old_length) in rows {
                last_id = id;
                processed += 1;

                let entry = match storage.block_bytes(old_offset.max(0) as u64, old_length.max(0) as u64) {
                    Some(bytes) if storage.decompress(&bytes).is_ok() => {
                        let hash = content_hash(&bytes);
                        match new_index.lookup(hash) {
                            Some(existing) => existing,
                            None => {
                                let offset = new_offset;
                                dat_writer
                                    .write_all(&bytes)
                                    .map_err(|e| format!("write rebuild dat failed: {e}"))?;
                                new_offset += bytes.len() as u64;
                                new_index
                                    .insert(hash, offset, bytes.len() as u64)
                                    .map_err(|e| format!("write rebuild index failed: {e}"))?;
                                unique_blocks += 1;
                                (offset, bytes.len() as u64)
                            }
                        }
                    }
                    _ => {
                        invalid_chapters += 1;
                        (0, 0)
                    }
                };

                let mut buf = [0u8; MAP_RECORD_SIZE];
                buf[0..8].copy_from_slice(&id.to_le_bytes());
                buf[8..16].copy_from_slice(&entry.0.to_le_bytes());
                buf[16..24].copy_from_slice(&entry.1.to_le_bytes());
                map_writer
                    .write_all(&buf)
                    .map_err(|e| format!("write rebuild map failed: {e}"))?;

                if processed % PROGRESS_EVERY == 0 {
                    state.set_processed(processed);
                }
            }
        }

        state.set_processed(processed);

        // 落地資料與索引
        let dat_file = dat_writer
            .into_inner()
            .map_err(|e| format!("flush rebuild dat failed: {e}"))?;
        dat_file
            .sync_all()
            .map_err(|e| format!("fsync rebuild dat failed: {e}"))?;
        let map_file = map_writer
            .into_inner()
            .map_err(|e| format!("flush rebuild map failed: {e}"))?;
        map_file
            .sync_all()
            .map_err(|e| format!("fsync rebuild map failed: {e}"))?;
        new_index
            .sync()
            .map_err(|e| format!("fsync rebuild index failed: {e}"))?;
        drop(new_index);

        // 寫 journal → 換檔
        state.set_phase(PHASE_SWAPPING);
        write_journal(&paths, false)?;

        std::fs::rename(&paths.dat_path, &paths.old_dat)
            .map_err(|e| format!("rename old dat failed: {e}"))?;
        std::fs::rename(&paths.new_dat, &paths.dat_path)
            .map_err(|e| format!("rename new dat failed: {e}"))?;
        std::fs::rename(&paths.idx_path, &paths.old_idx)
            .map_err(|e| format!("rename old idx failed: {e}"))?;
        std::fs::rename(&paths.new_idx, &paths.idx_path)
            .map_err(|e| format!("rename new idx failed: {e}"))?;

        storage
            .remap()
            .map_err(|e| format!("remap book.dat failed: {e}"))?;
        let reopened = DedupIndex::open(&paths.idx_path)
            .map_err(|e| format!("reopen rebuilt index failed: {e}"))?;
        storage.replace_index(Arc::new(reopened));

        // 單一交易更新 SQLite offset/length
        state.set_phase(PHASE_UPDATING);
        let mut tx = db
            .begin()
            .await
            .map_err(|e| format!("begin update transaction failed: {e}"))?;
        {
            let mut reader = BufReader::with_capacity(1 << 20, std::fs::File::open(&paths.map_path)
                .map_err(|e| format!("open rebuild map failed: {e}"))?);
            let mut buf = [0u8; MAP_RECORD_SIZE];
            loop {
                match reader.read_exact(&mut buf) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                    Err(e) => return Err(format!("read rebuild map failed: {e}")),
                }
                let id = i64::from_le_bytes(buf[0..8].try_into().unwrap());
                let offset = u64::from_le_bytes(buf[8..16].try_into().unwrap()) as i64;
                let length = u64::from_le_bytes(buf[16..24].try_into().unwrap()) as i64;
                sqlx::query("UPDATE chapters SET content_offset = ?1, content_length = ?2 WHERE id = ?3")
                    .bind(offset)
                    .bind(length)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| format!("update chapter offsets failed: {e}"))?;
            }
        }
        tx.commit()
            .await
            .map_err(|e| format!("commit offsets failed: {e}"))?;

        write_journal(&paths, true)?;
        Ok(())
    }
    .await;

    if let Err(e) = outcome {
        rollback(storage, &paths);
        return Err(e);
    }

    // 清理
    let new_size = std::fs::metadata(&paths.dat_path)
        .map(|m| m.len())
        .unwrap_or(0);
    let backup_path = if keep_backup {
        let backup = paths
            .dat_path
            .with_file_name(format!("book.dat.bak-{}", chrono::Local::now().format("%Y%m%d-%H%M%S")));
        match std::fs::rename(&paths.old_dat, &backup) {
            Ok(()) => Some(backup.to_string_lossy().to_string()),
            Err(e) => {
                log::warn!("keep backup failed: {e}");
                None
            }
        }
    } else {
        let _ = std::fs::remove_file(&paths.old_dat);
        None
    };
    let _ = std::fs::remove_file(&paths.old_idx);
    let _ = std::fs::remove_file(&paths.map_path);
    let _ = std::fs::remove_file(&paths.journal_path);

    let stats = RebuildStats {
        chapters: processed,
        unique_blocks,
        duplicate_refs: processed.saturating_sub(unique_blocks + invalid_chapters),
        invalid_chapters,
        old_size,
        new_size,
        saved_bytes: old_size as i64 - new_size as i64,
        duration_ms: started.elapsed().as_millis() as u64,
        keep_backup,
        backup_path,
        finished_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
    };
    state.finish_ok(stats.clone());
    log::info!(
        "storage rebuild done: {} chapters, {} unique blocks, {} → {} bytes ({} saved), {} ms",
        stats.chapters,
        stats.unique_blocks,
        stats.old_size,
        stats.new_size,
        stats.saved_bytes,
        stats.duration_ms
    );
    Ok(stats)
}

/// 失敗時回滾（呼叫端仍持有閘門 write）
fn rollback(storage: &NovelStorage, paths: &RebuildPaths) {
    log::warn!("storage rebuild failed, rolling back");

    if paths.old_dat.exists() {
        let _ = std::fs::remove_file(&paths.dat_path);
        if let Err(e) = std::fs::rename(&paths.old_dat, &paths.dat_path) {
            log::error!("rollback dat failed: {e}");
        }
    }
    if paths.old_idx.exists() {
        let _ = std::fs::remove_file(&paths.idx_path);
        if let Err(e) = std::fs::rename(&paths.old_idx, &paths.idx_path) {
            log::error!("rollback idx failed: {e}");
        }
    }
    let _ = std::fs::remove_file(&paths.new_dat);
    let _ = std::fs::remove_file(&paths.new_idx);
    let _ = std::fs::remove_file(&paths.map_path);
    let _ = std::fs::remove_file(&paths.journal_path);

    // 讓記憶體中的 mmap / 索引回到回滾後的檔案
    let _ = storage.remap();
    if let Ok(idx) = DedupIndex::open(&paths.idx_path) {
        storage.replace_index(Arc::new(idx));
    }
}

// ---------------------------------------------------------------------------
// Journal
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
struct Journal {
    committed: bool,
    dat_path: String,
    idx_path: String,
    old_dat: String,
    old_idx: String,
    new_dat: String,
    new_idx: String,
}

fn write_journal(paths: &RebuildPaths, committed: bool) -> Result<(), String> {
    let journal = Journal {
        committed,
        dat_path: paths.dat_path.to_string_lossy().to_string(),
        idx_path: paths.idx_path.to_string_lossy().to_string(),
        old_dat: paths.old_dat.to_string_lossy().to_string(),
        old_idx: paths.old_idx.to_string_lossy().to_string(),
        new_dat: paths.new_dat.to_string_lossy().to_string(),
        new_idx: paths.new_idx.to_string_lossy().to_string(),
    };
    let bytes = serde_json::to_vec_pretty(&journal).map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&paths.journal_path)
        .map_err(|e| format!("write journal failed: {e}"))?;
    file.write_all(&bytes)
        .map_err(|e| format!("write journal failed: {e}"))?;
    file.sync_all()
        .map_err(|e| format!("fsync journal failed: {e}"))?;
    Ok(())
}

/// 啟動時修復中斷的重建（必須在 [`NovelStorage::new`] 之前呼叫）
pub fn recover_interrupted_rebuild(dat_path: &Path) {
    let Some(dir) = dat_path.parent() else {
        return;
    };
    let journal_path = dir.join("rebuild.journal");
    if !journal_path.exists() {
        return;
    }

    let journal: Option<Journal> = std::fs::read(&journal_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok());

    let Some(journal) = journal else {
        log::warn!("invalid rebuild journal, removing");
        let _ = std::fs::remove_file(&journal_path);
        return;
    };

    let dat_path = PathBuf::from(&journal.dat_path);
    let idx_path = PathBuf::from(&journal.idx_path);
    let old_dat = PathBuf::from(&journal.old_dat);
    let old_idx = PathBuf::from(&journal.old_idx);

    if journal.committed {
        log::warn!("found committed rebuild journal, finishing cleanup");
        let _ = std::fs::remove_file(&old_dat);
        let _ = std::fs::remove_file(&old_idx);
    } else {
        log::warn!("found incomplete rebuild journal, rolling back");
        if old_dat.exists() {
            let _ = std::fs::remove_file(&dat_path);
            let _ = std::fs::rename(&old_dat, &dat_path);
        }
        if old_idx.exists() {
            let _ = std::fs::remove_file(&idx_path);
            let _ = std::fs::rename(&old_idx, &idx_path);
        }
    }

    let _ = std::fs::remove_file(&journal.new_dat);
    let _ = std::fs::remove_file(&journal.new_idx);
    let _ = std::fs::remove_file(dir.join("book.map.tmp"));
    let _ = std::fs::remove_file(&journal_path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let n = SEQ.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "novel-rebuild-{tag}-{}-{}-{}",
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

    /// 模擬「換檔後、更新 SQLite 前」崩潰 → 重啟應回滾到舊檔
    #[test]
    fn recover_rolls_back_uncommitted_rebuild() {
        let dir = temp_dir("rollback");
        let dat_path = dir.join("book.dat");
        let idx_path = dir.join("book.idx");
        let paths = RebuildPaths::new(&dat_path, &idx_path).unwrap();

        std::fs::write(&dat_path, b"OLD-DAT").unwrap();
        std::fs::write(&idx_path, b"OLD-IDX").unwrap();
        std::fs::write(&paths.new_dat, b"NEW-DAT").unwrap();
        std::fs::write(&paths.new_idx, b"NEW-IDX").unwrap();
        write_journal(&paths, false).unwrap();

        // 換檔（崩潰前）
        std::fs::rename(&dat_path, &paths.old_dat).unwrap();
        std::fs::rename(&paths.new_dat, &dat_path).unwrap();
        std::fs::rename(&idx_path, &paths.old_idx).unwrap();
        std::fs::rename(&paths.new_idx, &idx_path).unwrap();

        recover_interrupted_rebuild(&dat_path);

        assert_eq!(std::fs::read(&dat_path).unwrap(), b"OLD-DAT");
        assert_eq!(std::fs::read(&idx_path).unwrap(), b"OLD-IDX");
        assert!(!paths.journal_path.exists());
        assert!(!paths.old_dat.exists());
        assert!(!paths.old_idx.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// journal 已標記 committed → 重啟應保留新檔並清掉舊檔
    #[test]
    fn recover_finishes_committed_rebuild() {
        let dir = temp_dir("commit");
        let dat_path = dir.join("book.dat");
        let idx_path = dir.join("book.idx");
        let paths = RebuildPaths::new(&dat_path, &idx_path).unwrap();

        std::fs::write(&dat_path, b"NEW-DAT").unwrap();
        std::fs::write(&idx_path, b"NEW-IDX").unwrap();
        std::fs::write(&paths.old_dat, b"OLD-DAT").unwrap();
        std::fs::write(&paths.old_idx, b"OLD-IDX").unwrap();
        write_journal(&paths, true).unwrap();

        recover_interrupted_rebuild(&dat_path);

        assert_eq!(std::fs::read(&dat_path).unwrap(), b"NEW-DAT");
        assert_eq!(std::fs::read(&idx_path).unwrap(), b"NEW-IDX");
        assert!(!paths.journal_path.exists());
        assert!(!paths.old_dat.exists());
        assert!(!paths.old_idx.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 損壞的 journal → 直接移除，不動資料檔
    #[test]
    fn recover_ignores_invalid_journal() {
        let dir = temp_dir("invalid");
        let dat_path = dir.join("book.dat");
        std::fs::write(&dat_path, b"DATA").unwrap();
        std::fs::write(dir.join("rebuild.journal"), b"not json").unwrap();

        recover_interrupted_rebuild(&dat_path);

        assert_eq!(std::fs::read(&dat_path).unwrap(), b"DATA");
        assert!(!dir.join("rebuild.journal").exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
