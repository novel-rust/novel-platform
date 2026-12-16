# Sidecar Crawler — Playwright 渲染邊車

Phase 3 Slow Path：當 Fast Path（Rust `reqwest` 直連）遭遇 Cloudflare、JS 渲染、
403/429 或正文為空時，主站會自動改呼叫本服務，取得瀏覽器渲染後的 HTML，
再交回 Rust 後端清洗、本地化與入庫。

- 預設位址：`http://127.0.0.1:3001`
- 僅綁定本機，不對外公開
- 進程完全獨立，主站不需要 Node.js 也能啟動

## 反爬強化（Phase 3.1）

- **Stealth + 真實環境偽裝**：`playwright-extra` + stealth plugin，加上一致的
  UA / 語系 / 時區 / 硬體 / WebGL / `navigator.userAgentData` persona；
  同一網站 30 分鐘內沿用同一 persona。
- **資源策略**：只阻擋媒體（video/audio）與已知追蹤/廣告域名；
  CSS、圖片、字型放行，讓頁面更接近真實瀏覽器。
- **精準正文等待**：Rust 端會把 `content_selector` 傳給 Sidecar；
  Sidecar 等到節點出現且文字達門檻才視為完成，而不是只等 `domcontentloaded`。
- **指紋一致性**：`screen` 與 viewport 對齊、WebRTC 封鎖非代理 UDP、
  `outerWidth/outerHeight` 對齊；`/fingerprint` 可自檢。
- **Cloudflare / Turnstile**：偵測 challenge、等待自動完成、
  嘗試以人類滑鼠軌跡點擊 Turnstile，並以記憶體 cookie jar 重用
  `cf_clearance` / `__cf_bm`；失敗時可自動換新 Context 重試一次。
- **瀏覽器模式**：使用完整 Chromium 的 `channel=chromium` 新 headless 模式、
  移除 `--enable-automation`、啟用 SwiftShader WebGL。

## 需求

- Node.js >= 20
- Chromium（由 Playwright 管理）

## 安裝

```bash
cd sidecar-crawler
npm install
npx playwright install chromium
```

## 啟動

```bash
npm start
# 或開發模式（檔案變更自動重啟）
npm run dev
```

健康檢查：

```bash
curl http://127.0.0.1:3001/health
```

## API

### `GET /render?url=<encoded>[&selector=...][&referer=...]`

回傳瀏覽器渲染後的 HTML（`text/html`）。

- `selector`：選填，等待特定正文節點出現且文字達門檻。
- `referer`：選填，僅接受 same-origin 的 http/https URL；否則忽略。

```bash
curl -G 'http://127.0.0.1:3001/render' \
  --data-urlencode 'url=https://example.com/chapter/1' \
  --data-urlencode 'selector=#content'
```

回應標頭包含：

| 標頭 | 說明 |
|---|---|
| `X-Target-Status` | 來源網站 HTTP 狀態 |
| `X-Final-Url` | 最終 URL（可能經重新導向） |
| `X-Render-Ms` | 從收到請求到回應的總時間（含排隊） |
| `X-Queue-Ms` | 等待併發許可的時間 |
| `X-Content-Found` | 是否找到 selector 且文字達門檻 |
| `X-Challenge` | 是否仍處於 challenge 狀態 |
| `X-Persona` | 本次使用的 persona id |
| `X-Retry` | 是否使用了第二次嘗試 |

錯誤一律回傳 JSON `{ "error": "..." }`，不包含 stack trace。

### `GET /health`

回傳瀏覽器連線、進行中 Context、佇列、persona/cookie jar 數量、RSS 與版本資訊，
不會觸發渲染。

### `GET /fingerprint`

啟動一個臨時 Context，回傳目前 persona 的關鍵指紋自檢值：
`webdriver`、UA、platform、languages、timezone、screen/viewport、plugins、
WebGL vendor/renderer、`userAgentData`、`connection` 等。
僅供除錯，不會爬取外部網站。

## 環境變數

| 變數 | 預設 | 說明 |
|---|---|---|
| `SIDECAR_HOST` | `127.0.0.1` | 綁定位址；容器內需設 `0.0.0.0` |
| `SIDECAR_PORT` | `3001` | 監聽埠 |
| `SIDECAR_MAX_CONCURRENCY` | `4` | 同時開啟的 Chromium Context 上限 |
| `SIDECAR_MAX_QUEUE` | `8` | 排隊上限；超過回 429 |
| `SIDECAR_NAV_TIMEOUT_MS` | `20000` | 單頁導航逾時 |
| `SIDECAR_RENDER_TIMEOUT_MS` | `60000` | 整體渲染逾時（含 challenge 與一次重試） |
| `SIDECAR_CONTENT_WAIT_MS` | `10000` | 等待正文節點的時間 |
| `SIDECAR_CHALLENGE_TIMEOUT_MS` | `20000` | 單次 challenge 處理時間 |
| `SIDECAR_MIN_CONTENT_LENGTH` | `50` | 正文節點最少字數 |
| `SIDECAR_RETRY_ON_CHALLENGE` | `1` | challenge/空正文時是否換 Context 重試；設 `0` 關閉 |
| `SIDECAR_CHROME_CHANNEL` | `chromium` | `chromium` = 完整 Chromium 新 headless；空字串 = 預設 headless shell |
| `SIDECAR_HEADLESS` | `true` | 設 `false` 需搭配 Xvfb |
| `SIDECAR_MEMORY_LIMIT_MB` | `512` | 超過時健康檢查回報 degraded，並在無進行中 Context 時退出等待守護重啟 |
| `SIDECAR_MIN_PAUSE_MS` / `SIDECAR_MAX_PAUSE_MS` | `2000` / `5000` | 人類閱讀停頓區間 |
| `SIDECAR_ALLOW_PRIVATE_HOSTS` | 未設定 | **僅測試用**；設 `1` 會放行內網 URL |
| `SIDECAR_PROXY_URL` | 未設定 | Sidecar 代理 URL，格式 `http://[user:pass@]host:port`；未設定則直連 |
| `SIDECAR_PROXY_POOL` | 未設定 | 逗號分隔多個代理 URL，用於 per-host 輪換（預設未啟用輪換邏輯） |
| `SIDECAR_BACKEND_URL` | `http://127.0.0.1:8080` | 後端管理 API 位址，Sidecar 從此取得代理設定 |

## API

### `GET /egress-ip`

回傳目前 Sidecar 進程的出口 IP（透過 https://api.ipify.org）。

- 若 Sidecar 啟用了代理，此 IP 為代理伺服器的出口 IP（若環境有透過系統代理路由）。
- 回應範例：`{"ip":"1.2.3.4","proxy":"http://proxy:3128"}` 或 `{"ip":"1.2.3.4","proxy":null}`


```bash
npm test
```

- `test/server.test.js`：HTTP 驗證、SSRF、錯誤形狀
- `test/render.integration.test.js`：真 Chromium、JS 執行、CSS/圖片放行、媒體阻擋、
  延遲正文等待、challenge 處理、Context 清理、併發上限
- `test/queue.test.js`：併發已滿且無排隊空間時的 429
- `test/challenge.test.js`：challenge 關鍵字、challenge URL、追蹤器判斷
- `test/fingerprint.test.js`：stealth + persona 指紋一致性

實測 `https://nowsecure.nl`（Cloudflare 測試站）可成功通過並取得正文；
頑固 challenge 仍可能失敗，此時會回傳 `X-Challenge: true`，由主站標記失敗並觸發熔斷。

## 壓力測試

需先啟動服務：

```bash
SIDECAR_URL=http://127.0.0.1:3001 \
STRESS_URLS=https://example.com \
STRESS_CONCURRENCY=10 \
npm run stress
```

輸出包含成功率、狀態碼分佈、P50/P95 延遲、RSS 與殘留 Context 數。

## 部署

### pm2

```bash
npm install -g pm2
pm2 start ecosystem.config.cjs
pm2 save
pm2 startup
```

`ecosystem.config.cjs` 已設定 `autorestart`、`max_memory_restart: 512M`。

### systemd

```bash
sudo cp deploy/sidecar-crawler.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now sidecar-crawler
```

請先確認 `WorkingDirectory`、`User` 與 `PLAYWRIGHT_BROWSERS_PATH` 符合實際環境。

### Docker

```bash
cd sidecar-crawler

# 可連線 mcr.microsoft.com：使用 Playwright 官方映像（建置較快）
docker compose up -d --build

# 無法連線 mcr.microsoft.com：改用 Docker Hub Node 版
SIDECAR_DOCKERFILE=Dockerfile.node docker compose up -d --build

# 或直接建置 / 啟動
docker build -f Dockerfile.node -t novel-sidecar-crawler:latest .
docker run -d --name sidecar -p 127.0.0.1:3001:3001 novel-sidecar-crawler:latest
```

`Dockerfile.node` 會在建置時安裝 Chromium 與系統依賴，適合無法連線 MCR 的環境。

兩者皆已在 macOS + OrbStack（linux/arm64）實測：

- `Dockerfile`（Playwright 官方映像）：image 約 **2.4GB**；首次拉取 base image 約 15–20 分鐘，
  之後有 layer cache。`/health` 與 `/render` 均正常。
- `Dockerfile.node`（Docker Hub）：image 約 **2.1GB**、建置約 2–3 分鐘。`/health` 與 `/render` 均正常。

主機端只綁定 `127.0.0.1:3001`。若主站也在容器內，建議改用 internal network，
不要 publish 連接埠，並將主站 `SIDECAR_URL` 設為 `http://sidecar:3001`。

## 安全注意事項

- 正式環境**不要**設定 `SIDECAR_ALLOW_PRIVATE_HOSTS`。
- 服務只應綁定 `127.0.0.1` 或容器內部網路。
- `/render` 已做基本 SSRF 防護（拒絕 localhost、私有網段、非 http/https），
  但無法完全防禦 DNS rebinding；請勿對外公開此端點。
- `/render` 每次請求建立獨立無痕 Context，結束（含逾時）一定關閉。
