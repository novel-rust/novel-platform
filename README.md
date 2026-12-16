<div align="center">
  <img src="frontend-web/static/logo.svg" alt="Novel.Rust Logo" width="300" />
  <p><strong>高效能、單一執行檔部署的開源網路小說平台</strong></p>
  <p>
    <a href="./LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="MIT License" /></a>
    <img src="https://img.shields.io/badge/Rust-1.75%2B-orange.svg" alt="Rust 1.75+" />
    <img src="https://img.shields.io/badge/Backend-Actix--web-black.svg" alt="Actix-web" />
    <img src="https://img.shields.io/badge/Frontend-SvelteKit%20%2B%20React-ff3e00.svg" alt="SvelteKit + React" />
  </p>
</div>

---

**Novel.Rust**（`novel-platform`）是一套以 Rust 為核心打造的全端網路小說閱讀與管理系統。透過 `rust-embed` 將讀者前台（SvelteKit）與管理後台（React）於編譯期直接嵌入單一二進制執行檔 `novel-backend`，搭配嵌入式資料庫與零拷貝正文儲存引擎，開箱即用、無需額外配置 Nginx 或外部資料庫即可部署上線。

## 核心特色

- **單一執行檔部署**：單一二進制 `novel-backend` 同時提供讀者前台（`/`）、管理後台（`/admin`）、REST API（`/api/*`）與靜態上傳資源（`/covers/*`、`/banners/*`）。
- **零外部資料庫依賴**：
  - **SQLite**（`sqlx`）：儲存書籍中繼資料、章節索引、會員與管理員資料（啟動時自動建立並執行 `migrations/*.sql`）。
  - **Redb**：純 Rust 嵌入式 KV 引擎，驅動排行榜、最新更新與高速列表查詢。
  - **自研正文儲存（`NovelStorage`）**：結合 `memmap2` 零拷貝讀取、`zstd` 自訂詞典壓縮與 `xxh3` 內容去重。
  - **Moka 記憶體快取**：針對熱門書籍（30 分鐘 TTL）與章節正文（1 小時 TTL）提供高併發快取。
- **純 Rust 文本處理**：內建 `ferrous-opencc` 繁簡轉換（零 C 依賴）與 `aho-corasick` 雙層詞庫內容審查。
- **前後端分離體驗**：
  - **讀者前台（`frontend-web`）**：SvelteKit 打造，支援書庫檢索、排行榜、分卷目錄、多主題閱讀器、本地字體打包、書架、閱讀歷史與會員中心。
  - **管理後台（`frontend-admin`）**：React + Vite 打造，提供儀表板統計、書籍／章節管理、分類標籤、輪播圖、會員／管理員權限、站點設定與爬蟲排程管理。

## 專案結構

```text
novel-platform/
├── Cargo.toml           # Rust Workspace 根設定
├── backend/             # Rust 後端（Actix-web + SQLite + Redb + NovelStorage + rust-embed）
├── frontend-web/        # SvelteKit 讀者前台（建構產物編譯期嵌入後端）
├── frontend-admin/      # React 管理後台（建構產物編譯期嵌入後端）
├── sidecar-crawler/     # Node.js 選用爬蟲 Sidecar
├── data/                # 運行時數據目錄（novel.db、redb_db、novel_storage、covers、banners）
├── build-release.sh     # 一鍵生產建構與打包腳本（產出 dist-bundle/）
├── dev-deploy.sh        # 開發環境一鍵重建與重啟腳本
└── DEPLOYMENT.md        # 完整部署與維運指南
```

## 環境需求

| 項目 | 需求 |
| :--- | :--- |
| 作業系統 | Linux x86_64 / ARM64（建議）或 macOS |
| Rust | 1.75+（`rustup update`） |
| Node.js | 18+（僅建構前台時需要；生產環境執行二進制無需 Node.js） |
| 磁碟空間 | 執行檔約 30–50 MB，數據目錄視藏書量而定 |

## 快速開始

### 1. 一鍵建構生產包（建議）

```bash
./build-release.sh
```

腳本將依序執行：建構讀者前台（含 `svelte-check`）→ 建構管理後台 → `cargo build --release --locked -p novel-backend` → 組裝可直接部署的 `dist-bundle/`（包含 `novel-backend`、`data/`、`.env` 與 `.env.example`）。

### 2. 手動建構

> ⚠️ `rust-embed` 會於**編譯期**讀取 `frontend-web/build/` 與 `frontend-admin/dist/`，因此必須先建構兩個前端再編譯 Rust 後端。

```bash
# (1) 建構讀者前台
cd frontend-web && npm ci && npm run build && cd ..

# (2) 建構管理後台
cd frontend-admin && npm ci && npm run build && cd ..

# (3) 編譯 Rust 後端（產物位於 target/release/novel-backend）
cargo build --release --locked -p novel-backend
```

### 3. 設定環境變數並啟動

在執行目錄下建立 `.env`（可參考 `.env.example`）：

```bash
cp .env.example .env
./novel-backend
```

主要環境變數說明（詳見 [DEPLOYMENT.md](./DEPLOYMENT.md)）：

| 變數 | 預設值 | 說明 |
| :--- | :--- | :--- |
| `NOVEL_HOST` | `0.0.0.0` | 監聽位址（`0.0.0.0` 對外服務，`127.0.0.1` 僅限本機） |
| `NOVEL_PORT` | `8080` | 監聽埠（1–65535） |
| `JWT_SECRET` | 開發用預設 | **正式環境必填**；未設定時會印出警告 |
| `RUST_LOG` | `info` | 日誌等級（`off` / `error` / `warn` / `info` / `debug` / `trace`） |
| `CORS_ALLOWED_ORIGINS` | 同源 | 逗號分隔的允許跨網域來源；預設僅放行同源請求 |

### 4. 首次初始化

啟動後伺服器預設監聽 `http://0.0.0.0:8080`：

- **讀者前台**：`/`
- **管理後台**：`/admin`
- **健康檢查**：`GET /health`
- **建立首位管理員**：當全新資料庫尚無任何管理員時，可透過 `POST /api/auth/register` 建立第一個管理員帳號；一旦 `admin_users` 表有資料後，該公開註冊端點將永久回傳 `403`，後續管理員請登入後台於「管理員管理」頁面新增。

完整 API 端點清單、錯誤回傳格式、故障排除與維運細節，請參閱 [DEPLOYMENT.md](./DEPLOYMENT.md)。

## 開源授權

本專案採用最寬鬆的 **[MIT License](./LICENSE)** 開放源代碼：您可以自由地使用、複製、修改、合併、發布、分發或進行商業用途，僅需在副本中保留原作者之版權聲明與本授權聲明。
