# 部署說明文件

本文件說明如何將 **novel-platform** 從源碼編譯並部署到生產環境。

## 一、部署架構概述

採用 **單一執行檔部署**（Phase D）：

- 單一二進制 `novel-backend` 同時提供讀者前台（SvelteKit SPA）、管理後台（React SPA）與 Actix-web API（`/api/*`），監聽位址由 `.env` 的 `NOVEL_HOST` / `NOVEL_PORT` 決定（預設 `0.0.0.0:8080`，可對外服務）
- 兩個前台的建構產物（`frontend-web/build/`、`frontend-admin/dist/`）皆透過 `rust-embed` **編譯期嵌入**二進制，運行時無需額外靜態檔
- 運行時數據位於 `data/` 目錄（SQLite、Redb、`.dat/.idx`、上傳封面與輪播圖）
- 不再需要 Leptos / WASM / cargo-leptos，也不需要 `public/` 或 `target/site/pkg/`

**生產環境僅需複製部署包 `dist-bundle/`（或等效內容）：**

1. 二進制（`novel-backend`）
2. `data/` 目錄
3. `.env`（監聽位址／埠、JWT secret、CORS 等設定）

無需額外配置 Nginx 反向代理或資料庫服務（SQLite 與 Redb 皆為嵌入式資料庫）。
若直接對外服務，建議在防火牆只開放 `NOVEL_PORT`，並以 TLS 反向代理保護管理後台。

### 路由順序

`/api` → `/admin` → `/covers`、`/banners` → `/*any`（讀者前台 SPA fallback）。
新增端點時務必維持此順序，否則會被 SPA fallback 攔成 HTML。

## 二、環境要求

| 項目 | 要求 |
|------|------|
| OS | Linux x86_64 / ARM64（建議） |
| Rust | 1.75+（`rustup update`） |
| Node.js | 18+（建構讀者前台與管理後台時需要；執行時不需要） |
| 磁碟空間 | 執行檔約 30–50MB，數據目錄視小說量而定 |

**環境變數：**

伺服器啟動時會自動載入工作目錄下的 `.env`（已存在的系統環境變數優先）。
範例見專案根目錄 `.env.example`；修改後需重新啟動。

| 變數 | 預設 | 說明 |
|---|---|---|
| `NOVEL_HOST` | `0.0.0.0` | 監聽位址；`0.0.0.0` 對外服務、`127.0.0.1` 僅限本機 |
| `NOVEL_PORT` | `8080` | 監聽埠（1–65535） |
| `JWT_SECRET` | 開發用預設 | 正式環境必填；未設定時使用開發預設並印出警告 |
| `RUST_LOG` | `info` | `off`/`error`/`warn`/`info`/`debug`/`trace` |
| `CORS_ALLOWED_ORIGINS` | 同源 | 逗號分隔的允許來源（如 `https://admin.example.com`）。預設只放行「同源」請求（含 Vite 產物 `crossorigin` 屬性的同源請求）；跨網域來源一律拒絕 |

## 三、編譯與部署步驟

### 1. 一鍵建構（建議）

```bash
./build-release.sh
```

腳本依序執行：建構讀者前台（含 `svelte-check`）→ 建構管理後台 → `cargo build --release --locked -p novel-backend` → 組裝 `dist-bundle/`。
產出的 `dist-bundle/` 會包含二進制、`data/`、`.env`（由根目錄 `.env` 複製）與 `.env.example`。

> 為避免 `data/` 在伺服器執行中被複製成不一致的快照，腳本偵測到 `novel-backend`
> 正在執行時會中止；確定要略過檢查可設 `ALLOW_RUNNING_SERVER=1`（不建議）。

### 2. 手動建構

```bash
# (1) 讀者前台（rust-embed 編譯期需要 build/）
cd frontend-web && npm ci && npm run build && cd ..

# (2) 管理後台（同上）
cd frontend-admin && npm ci && npm run build && cd ..

# (3) 後端（Release；兩個 dist/ 會被嵌入二進制）
cargo build --release --locked -p novel-backend

# 產物：target/release/novel-backend
```

> `rust-embed` 於**編譯期**讀取 `frontend-web/build/` 與 `frontend-admin/dist/`；
> 若目錄不存在會編譯失敗，因此兩個前端必須先建構。

### 3. 準備生產環境數據目錄

將工作區根目錄下的 `data/` 複製到伺服器（或使用 `build-release.sh` 已組裝的 `dist-bundle/data/`）：

```bash
cp -r data /path/to/deploy/
```

`data/` 包含：

- `novel.db` — SQLite 資料庫（首次運行時自動建立並執行遷移）
- `redb_db/` — Redb KV 資料庫（目錄內自動建立 `redb.db`；或檔案形式的 `data/redb_db`，兩種佈局皆相容）
- `novel_storage/` — 小說正文 `.dat` / `.idx` 檔案

### 4. 啟動伺服器

在部署包目錄下建立／修改 `.env`（可從 `.env.example` 複製），設定監聽位址與埠：

```bash
cp .env.example .env
# 對外服務（預設）
# NOVEL_HOST=0.0.0.0
# NOVEL_PORT=8080
# 僅限本機
# NOVEL_HOST=127.0.0.1
```

然後執行（工作目錄需為部署包根目錄，`data/` 以相對路徑載入；上傳檔另需 `data/covers`、`data/banners`）：

```bash
./novel-backend
```

伺服器將在 `http://<NOVEL_HOST>:<NOVEL_PORT>` 提供（預設 `0.0.0.0:8080`，本機可用 `http://127.0.0.1:8080`）：

| 路徑 | 內容 |
|---|---|
| `/`、`/detail/*`、`/chapter/*` … | 讀者前台（React SPA，SPA fallback 到 `index.html`） |
| `/assets/*` | 讀者前台 JS/CSS（內容雜湊，長快取） |
| `/admin`、`/admin/*` | 管理後台（React SPA） |
| `/api/*` | 後端 API |
| `/covers/*`、`/banners/*` | 上傳的封面與輪播圖 |
| `GET /health` | 健康檢查 |

## 四、首次運行流程

伺服器啟動時會依序執行：

1. **SQLite 初始化** — 開啟 `data/novel.db`（不存在時自動建立），套用 PRAGMA 優化，並自動執行 `migrations/*.sql` 遷移
2. **Redb 初始化** — 開啟 `data/redb_db`（目錄佈局時於其內建立 `redb.db`），建立熱門排行榜、最新更新、熱門快取等表
3. **NovelStorage 初始化** — mmap 映射 `data/novel_storage/book.dat`，載入 `data/zstd_dict.bin`（缺失時建立空結構佔位）
4. **Moka 快取初始化** — 建立熱門書籍（30 分鐘 TTL）與章節內容（1 小時 TTL）快取
5. **Actix-web 伺服器啟動** — 依 `.env` 的 `NOVEL_HOST` / `NOVEL_PORT` 監聽（預設 `0.0.0.0:8080`），提供 `/api/*`、`/admin/*`、`/covers`、`/banners` 與讀者前台 SPA

**第一個管理員：** 全新資料庫沒有任何管理員時，`POST /api/auth/register` 允許建立第一個帳號
（首次安裝 bootstrap）；一旦 `admin_users` 有任何資料，公開註冊即永久回 403。
之後請登入後台，在「管理員管理」頁按「新增管理員」建立其他帳號。

## 五、API 一覽

### 讀者前台（公開）

| 路徑 | 說明 |
|------|------|
| `GET /api/reader/home` | 首頁聚合（banners、推薦、新書、經典、最近更新） |
| `GET /api/reader/books` | 書庫（`tag`、`status`、`sort`、`page`、`pageSize`） |
| `GET /api/reader/books/{publicId}` | 書籍詳情 |
| `GET /api/reader/books/{publicId}/catalogue` | 目錄（分卷） |
| `GET /api/reader/books/{publicId}/chapters/{n}` | 章節內文（含 prev/next） |
| `GET /api/reader/books/{publicId}/related` | 同類推薦 |
| `GET /api/reader/search?q=` | 搜尋 |
| `GET /api/reader/tags` | 標籤（`featured` / `grouped`） |
| `GET /api/reader/rankings` | 排行榜（`type`、`period`、分頁） |
| `GET /api/reader/curated/{type}` | 策展（`strongly` / `new` / `classic`） |
| `GET /api/reader/updates` | 最近更新 |
| `GET /api/reader/banners` | 輪播圖 |

### 讀者會員（`reader_session` cookie）

| 路徑 | 說明 |
|------|------|
| `POST /api/reader/auth/register`、`login`、`logout` | 註冊／登入／登出 |
| `GET /api/reader/auth/session` | 目前登入者（未登入 401） |
| `GET /api/reader/me`、`PATCH /api/reader/me` | 個人資料 |
| `PUT /api/reader/me/password` | 修改密碼 |
| `GET /api/reader/me/bookshelf`、`POST|DELETE …/bookshelf/{bookId}` | 書架 |
| `GET /api/reader/me/history`、`PUT|DELETE …/history/{bookId}` | 閱讀歷史 |
| `GET /api/reader/me/messages`、`PATCH|DELETE …/messages/{id}` | 訊息 |
| `POST /api/reader/recommendations` | 推薦好書投稿 |

### 管理後台（`Authorization: Bearer`）

| 路徑 | 說明 |
|------|------|
| `GET /health` | 健康檢查 |
| `GET /api/books`、`GET /api/books/:id` | 書籍列表／詳情 |
| `GET /api/books/:id/chapters` | 章節列表 |
| `GET /api/chapters/:book_id/:chapter_id` | 章節內容 |
| `GET /api/search?q=...` | 搜尋（後台形狀） |
| `GET /api/rankings` | 排行榜 |
| `POST /api/auth/login` | 管理員登入 |
| `POST /api/auth/register` | 僅首次安裝（尚無管理員）建立第一個帳號；之後一律 403 |
| `GET /api/admin/users`、`POST /api/admin/users` | 後台管理員列表／新增管理員（需登入） |
| `PUT /api/admin/users/:id/status`、`PUT /api/admin/users/:id/reset-password` | 啟用停用／重置管理員密碼 |
| `GET /api/stats` | 儀表板統計 |
| `GET /api/users/:id`、`PUT /api/users/:id/status` | 會員管理 |
| `GET /api/settings`、`PUT /api/settings` | 站點設置 |
| `GET /admin` | 管理後台入口（rust-embed） |

### 錯誤回傳格式（E-01 canonical 形狀）

所有 API 錯誤回傳統一為 JSON，僅含兩個欄位：

```json
{ "error": "<error_type>", "message": "<人類可讀訊息>" }
```

| HTTP 狀態碼 | `error` | 說明 |
|-------------|---------|------|
| 400 | `bad_request` | 請求參數錯誤 |
| 401 | `unauthorized` | 未認證 |
| 403 | `forbidden` | 已認證但無權限（如帳號已禁用） |
| 404 | `not_found` | 資源不存在 |
| 409 | `conflict` | 資源衝突（如用戶名/分類名已存在） |
| 500 | `internal_server_error` | 內部錯誤 |
| 500 | `database_error` | 資料庫錯誤 |
| 500 | `storage_error` | 儲存引擎錯誤 |

範例：

```json
{ "error": "not_found", "message": "book not found" }
```

前端讀取規則：`err.response.data.message ?? err.response.data.error`。

> 備註：E-02 後所有 handler 均已改用 `ApiError` 回傳此形狀；新增端點一律使用 canonical 形狀。

## 六、故障排除

| 現象 | 可能原因與解法 |
|------|----------------|
| `data/novel.db` 無法寫入 | 檢查執行檔對 `data/` 目錄是否有寫入權限 |
| `data/novel_storage/book.dat` 不存在 | 伺服器會建立空結構佔位，但章節內容 API 會回傳儲存錯誤；生產環境應備齊 `.dat` 與 `.idx` |
| 快取未命中導致頻繁查庫 | 檢查 Moka 快取大小與 TTL 是否符合預期；使用 `GET /api/rankings` 等端點觀察回應時間 |
| 端口衝突 | 預設 8080；以 `NOVEL_PORT` 調整，勿在同機另啟其他服務佔用該埠 |
| 讀者前台回 404 / 白屏 | 確認 `frontend-web/build/` 在**編譯時**存在（rust-embed 於編譯期嵌入）；改版後需重新建置並重啟 |
| `/_app/immutable/*.js` 404 | 部署了舊的 `index.html` 或舊二進制；`index.html` 為 `no-cache`，`/_app/immutable/*` 為長快取，直接重新整理即可 |
| 跨網域請求被瀏覽器擋下 | 前後端同源時會自動放行（含 `crossorigin` 屬性的同源請求）；若前端在獨立網域，設定 `CORS_ALLOWED_ORIGINS` |
| 上傳封面／輪播圖 404 | 確認啟動時工作目錄含 `data/covers`、`data/banners`（上傳時會自動建立目錄） |

## 七、版本與回滾

後端版本由各子專案 `Cargo.toml` 控制。目前工作區結構：

```
novel-platform/
├── Cargo.toml          (workspace root；members = ["backend"])
├── backend/            (novel-backend：API + 讀者前台 + 管理後台，單一執行檔)
├── frontend-web/       (SvelteKit 讀者前台，建構產物由 rust-embed 嵌入)
├── frontend-admin/     (React 管理後台，建構產物由 rust-embed 嵌入)
├── data/               (生產環境數據)
└── dist-bundle/        (build-release.sh 組裝的部署包)
```

舊的 Leptos 前端（`frontend/`）已於 Phase D 移除。

如需回滾後端變更，可使用 git 回到先前的提交版本。

## 八、Phase 3 Sidecar 部署（可選）

Sidecar 是獨立的 Node.js + Playwright 進程，僅在 Fast Path 遭遇 Cloudflare、JS 渲染、
403/429 或正文為空時作為 Slow Path 使用。主站 Rust 二進制不需要 Node.js 也能啟動。

### 8.1 安裝

```bash
cd sidecar-crawler
npm install
npx playwright install chromium
```

### 8.2 啟動與驗證

```bash
npm start
curl http://127.0.0.1:3001/health
```

主站預設會連線 `http://127.0.0.1:3001`；也可用環境變數 `SIDECAR_URL`，
或後台「來源網站管理 → 外部 Sidecar 服務位址」覆寫（儲存於 settings，重啟後保留）。

### 8.3 常用環境變數

| 變數 | 預設 | 說明 |
|---|---|---|
| `SIDECAR_HOST` | `127.0.0.1` | 僅綁定本機；容器內設 `0.0.0.0` |
| `SIDECAR_PORT` | `3001` | 監聽埠 |
| `SIDECAR_MAX_CONCURRENCY` | `4` | 同時 Chromium Context 上限 |
| `SIDECAR_MAX_QUEUE` | `8` | 排隊上限，超過回 429 |
| `SIDECAR_NAV_TIMEOUT_MS` | `20000` | 單頁導航逾時 |
| `SIDECAR_RENDER_TIMEOUT_MS` | `60000` | 整體渲染逾時（含 challenge 與一次重試） |
| `SIDECAR_CONTENT_WAIT_MS` | `10000` | 等待正文節點時間 |
| `SIDECAR_CHALLENGE_TIMEOUT_MS` | `20000` | 單次 challenge 處理時間 |
| `SIDECAR_RETRY_ON_CHALLENGE` | `1` | challenge/空正文時換 Context 重試 |
| `SIDECAR_CHROME_CHANNEL` | `chromium` | 完整 Chromium 新 headless 模式 |
| `SIDECAR_MEMORY_LIMIT_MB` | `512` | 記憶體自我保護閾值 |
| `SIDECAR_MAX_CONCURRENT_REQUESTS`（主站） | `4` | Rust 端 Sidecar 專用 Semaphore |
| `SIDECAR_QUEUE_TIMEOUT_SECS`（主站） | `120` | Rust 端等待 Sidecar 許可的逾時；須大於單次渲染耗時（25–45 秒） |
| `SIDECAR_HTTP_TIMEOUT_SECS`（主站） | `75` | Rust 呼叫 Sidecar 的 HTTP 逾時 |
| `SIDECAR_PROXY_URL` | 未設定 | Sidecar 代理 URL，格式 `http://[user:pass@]host:port`；未設定則直連 |
| `SIDECAR_PROXY_POOL` | 未設定 | 逗號分隔多個代理 URL，用於 per-host 輪換（預設未啟用輪換邏輯） |
| `SIDECAR_BACKEND_URL` | `http://127.0.0.1:8080` | Sidecar 從此後端 API 獲取代理設定；若主站改用其他 `NOVEL_PORT` 需同步調整 |

主站另有 `SIDECAR_URL` 可指定 Sidecar 位址。

Sidecar 已內建：stealth + 一致 persona、CSS/圖片放行（只擋媒體與追蹤器）、
精準正文等待、Turnstile 點擊、Cloudflare cookie jar。頑固 challenge 失敗時
會回傳 `X-Challenge: true`，由主站標記失敗並觸發熔斷。

### 8.4 systemd

```bash
sudo cp sidecar-crawler/deploy/sidecar-crawler.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now sidecar-crawler
```

請依實際路徑調整 `WorkingDirectory`、`User` 與 `PLAYWRIGHT_BROWSERS_PATH`。
service 已設定 `Restart=always`、`MemoryMax=768M`。

### 8.5 Docker

```bash
cd sidecar-crawler

# 可連線 mcr.microsoft.com：使用官方 Playwright 映像
docker compose up -d --build

# 無法連線 mcr.microsoft.com（例如本機網路限制）：改用 Docker Hub Node 版
SIDECAR_DOCKERFILE=Dockerfile.node docker compose up -d --build
```

預設只 publish 到 `127.0.0.1:3001`。若主站也在容器內，建議改用 internal network，
將主站 `SIDECAR_URL` 設為 `http://sidecar:3001`，不要對外 publish。

`Dockerfile.node` 會在建置時執行 `npx playwright install --with-deps chromium`，
適合無法連線 MCR 的環境。兩種 Dockerfile 皆已於 macOS + OrbStack（linux/arm64）實測：

- `Dockerfile`（官方映像）：image 約 2.4GB；首次拉取 base image 約 15–20 分鐘，之後有 layer cache。
- `Dockerfile.node`（Docker Hub）：image 約 2.1GB、建置約 2–3 分鐘。

### 8.6 熔斷與監控

- 後台「爬蟲任務」頁可看到 Sidecar 線上/離線、最後響應、連續失敗與熔斷狀態。
- 連續失敗達門檻（預設 5 次）會自動熔斷，冷卻 300 秒後放行一次探測。
- 「一鍵熔斷開關」可手動停用/啟用 Slow Path；重新啟用會重置計數。
- 相關 API：
  - `GET /api/admin/crawl/sidecar/health`
  - `PUT /api/admin/crawl/sidecar/circuit`（body: `{ "enabled": false }`）
  - `PUT /api/admin/crawl/sidecar`（可更新 `url`、`failure_threshold`、`cooldown_secs`）

### 8.7 故障排除

| 現象 | 可能原因與解法 |
|---|---|
| 後台顯示 Sidecar 離線 | 確認 `curl http://127.0.0.1:3001/health`；檢查 systemd/pm2/Docker 狀態 |
| `Sidecar HTTP 狀態碼: 429` | 併發超過上限；調高 `SIDECAR_MAX_CONCURRENCY` 或降低主站併發 |
| `Sidecar 請求排隊逾時（30 秒）` | Rust 端 Semaphore 等待過久；檢查 Sidecar 是否卡住或渲染過慢 |
| `Sidecar 仍遭反爬 challenge 攔截` | 頑固 Turnstile；可調高 `SIDECAR_CHALLENGE_TIMEOUT_MS`／`SIDECAR_RENDER_TIMEOUT_MS`，或改用代理/更換出口 IP |
| `Sidecar 未找到正文節點或正文為空` | 確認 `content_selector` 正確；頁面可能需要登入或真的沒有正文 |
| Chromium 啟動失敗 | 執行 `npx playwright install --with-deps chromium`；容器請用官方 Playwright 映像 |
| 記憶體持續成長 | 確認 `max_memory_restart`／`MemoryMax` 生效；`/health` 的 `rssMb` 可觀察 |
| `private network urls are not allowed` | 正常 SSRF 防護；僅測試時可設 `SIDECAR_ALLOW_PRIVATE_HOSTS=1` |
| Sidecar 代理未生效 | 確認 `SIDECAR_PROXY_URL` 已設定；後台「爬蟲任務」頁可開啟/關閉代理；Sidecar 每 30 秒輪詢後端 `/api/admin/crawl/sidecar/proxy` |
| `/egress-ip` 回傳錯誤 | Sidecar 無法連線到 https://api.ipify.org；檢查網路連線或代理設定 |
