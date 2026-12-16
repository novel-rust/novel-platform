# 小說文本儲存格式規格（STORAGE_FORMAT）

本文檔為小說正文儲存引擎的權威格式說明，與 `backend/src/storage/mod.rs` 實作一致。
對應藍圖：海量本文以 `.idx`（索引）+ `.dat`（zstd 壓縮塊）存放，memmap2 零拷貝讀取。

## 一、檔案佈局

| 檔案 | 位置 | 說明 |
|------|------|------|
| `.dat` 資料檔 | `data/novel_storage/book.dat` | zstd 壓縮後的章節內容連續存放 |
| `.idx` 去重索引 | `data/novel_storage/book.idx` | mmap open-addressing hash 表：內容 hash → (offset, length)，見第三節 |
| 字典檔 | `data/zstd_dict.bin` | zstd 專屬壓縮字典（原始位元組） |
| SQLite | `data/novel.db` → `chapters` 表 | 偏移量/長度的權威來源（見第四節） |

## 二、.dat 資料檔格式

- 存放 zstd 壓縮後的章節內容塊，每個章節的內容被壓縮後連續寫入（append-only）。
- **沒有固定區塊大小**；每段的實際長度由索引（SQLite `content_length` 或 `.idx` 記錄）記錄。
- 壓縮參數：zstd level 3；有專屬字典時以該字典壓縮（H-02），空字典時退回無字典壓縮並警告。
- 讀取：`NovelStorage::read_chapter(offset, length)` 以 memmap 切片 `[offset..offset+length]` 解壓（H-01 字典解壓）。
- 寫入後原地重映射 mmap（H-03），同進程即可讀取新資料。

## 三、.idx 去重索引格式（二進位，little-endian）

`.idx` 自 2026-11 起改為**去重索引**：以「壓縮後 block 的內容 hash」為鍵，
查詢既有資料塊位置，避免重複寫入。設計與取捨詳見
[`STORAGE_DEDUP_AND_REBUILD.md`](./STORAGE_DEDUP_AND_REBUILD.md)。

### 3.1 標頭（64 位元組）

| 偏移 | 大小 | 欄位 | 值 |
|------|------|------|----|
| 0 | 8 | magic | `NVIDX\0\0\0` |
| 8 | 4 | version | `u32 LE`，目前 `1` |
| 12 | 4 | slot_size | `u32 LE`，固定 `32` |
| 16 | 8 | capacity | `u64 LE`，槽位數（非 2 的冪） |
| 24 | 8 | count | `u64 LE`，已使用槽位數 |
| 32 | 8 | flags | `u64 LE`，保留 |
| 40 | 24 | reserved | 保留（歸零） |

### 3.2 槽位（每筆 32 位元組）

| 欄位 | 大小 | 類型 | 說明 |
|------|------|------|------|
| hash | 16 位元組 | u128 LE | `xxh3_128`（壓縮後 block） |
| offset | 8 位元組 | u64 LE | 在 `.dat` 檔案中的偏移量 |
| length | 8 位元組 | u64 LE | 壓縮後內容在 `.dat` 中的長度 |

- 空槽：三個欄位全為 0；真實 hash = 0 時正規化為 1。
- 定址：`bucket = (hash as u128 * capacity as u128) >> 64`（fastrange）。
- 探測：線性探測、尾端回繞；負載因子達 0.7 時 2× 擴容（`.idx.tmp` → rename）。
- 命中後仍會比對 `xxh3_128(mmap[offset..offset+length])`，索引與資料不一致時自動視為 miss。

> `.idx` 是**可丟棄的加速結構**，權威仍是 `book.dat` + SQLite。
> 遺失或損壞只會失去一次去重機會，可透過後台「重建」復原。

## 四、SQLite 對應關係（目前權威來源）

`chapters` 表（`migrations/0001_initial.up.sql`）：

| 欄位 | 對應儲存格式 |
|------|--------------|
| `id` | 章節 ID（`.idx` 的 chapter_id 對應值） |
| `book_id`、`chapter_num` | 定位鍵（`UNIQUE(book_id, chapter_num)`） |
| `content_offset` | `.dat` 偏移量（`.idx` 記錄的 offset 對應值，單位：位元組） |
| `content_length` | `.dat` 壓縮段長度（`.idx` 記錄的 length 對應值，單位：位元組） |
| `word_count` | 章節字數（原文長度衍生值） |

讀取流程：先查 SQLite 取得 `(content_offset, content_length)`，再以 `NovelStorage::read_chapter` 解壓對應 `.dat` 區段。

## 六、定位策略（已更新：2026-11）

**決策：SQLite 仍是 `(offset, length)` 的權威來源；`.idx` 轉為「內容 hash → 位置」的去重索引，並在寫入路徑即時讀取。**

理由：

1. 原始 H-05 決策（`.idx` 不落地）保留 SQLite 單一權威的優點，但無法避免重複追加。
2. 去重需要一個「SQLite 章節記錄遺失後仍存在」的鍵 → 內容 hash，存於獨立檔最合適。
3. `.idx` 被定義為可丟棄的加速結構：命中時仍驗證實際位元組 hash，因此索引損壞不會導致讀錯。
4. 章節讀取仍只依賴 SQLite 的 `content_offset` / `content_length`，不改變讀取路徑。

`ChapterIndex` / `IndexHeader` 舊結構體已移除，改由 `storage::index::DedupIndex` 取代。

## 五、字典格式

- 檔案：`data/zstd_dict.bin`，內容為 zstd 訓練所得詞典的原始位元組（`zstd_dict` 直接餵入 `Decoder::with_dictionary` / `Encoder::with_dictionary`）。
- 空字典檔（0 位元組）：視為未啟用字典，壓縮/解壓均退回無字典模式（寫入時警告）。
- 字典與壓縮段的對應：以字典壓縮的幀（frame）會在幀頭標記 dictID；帶字典的解碼器可同時讀取無字典舊幀（H-01 相容）。
