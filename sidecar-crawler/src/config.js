//! Sidecar 執行期設定。
//! 所有值皆可用環境變數覆寫；非法值一律回退到安全預設。

function toInt(value, fallback, { min = 0, max = Number.MAX_SAFE_INTEGER } = {}) {
  const parsed = Number.parseInt(value, 10)
  if (!Number.isFinite(parsed)) return fallback
  return Math.min(Math.max(parsed, min), max)
}

const minPauseMs = toInt(process.env.SIDECAR_MIN_PAUSE_MS, 2_000, { min: 0 })
const maxPauseMs = Math.max(
  minPauseMs,
  toInt(process.env.SIDECAR_MAX_PAUSE_MS, 5_000, { min: 0 }),
)

// 已知追蹤 / 廣告域名：只擋這些，其餘資源（含 CSS/圖片/字型）放行
const TRACKER_HOST_PATTERNS = [
  /(^|\.)google-analytics\.com$/,
  /(^|\.)googletagmanager\.com$/,
  /(^|\.)doubleclick\.net$/,
  /(^|\.)googlesyndication\.com$/,
  /(^|\.)googleadservices\.com$/,
  /(^|\.)facebook\.(com|net)$/,
  /(^|\.)hotjar\.com$/,
  /(^|\.)segment\.(io|com)$/,
  /(^|\.)mixpanel\.com$/,
  /(^|\.)sentry\.io$/,
  /(^|\.)newrelic\.com$/,
  /(^|\.)clarity\.ms$/,
  /(^|\.)adsrvr\.org$/,
  /(^|\.)criteo\.(com|net)$/,
  /(^|\.)taboola\.com$/,
  /(^|\.)outbrain\.com$/,
  /(^|\.)amazon-adsystem\.com$/,
]

function log(level, message) {
  console.log(`[Sidecar] ${String(level).toUpperCase()} ${message}`)
}

export const config = {
  // 僅綁定位於本機，避免對外暴露 Chromium 渲染能力
  host: process.env.SIDECAR_HOST || '127.0.0.1',
  port: toInt(process.env.SIDECAR_PORT, 3001, { min: 1, max: 65535 }),

  // 單一頁面導航與整體渲染上限（含 challenge 與一次重試）
  navTimeoutMs: toInt(process.env.SIDECAR_NAV_TIMEOUT_MS, 20_000, { min: 1_000 }),
  renderTimeoutMs: toInt(process.env.SIDECAR_RENDER_TIMEOUT_MS, 60_000, { min: 5_000 }),

  // 精準等待正文節點與 challenge 的時間預算
  contentWaitTimeoutMs: toInt(process.env.SIDECAR_CONTENT_WAIT_MS, 10_000, {
    min: 500,
  }),
  challengeTimeoutMs: toInt(process.env.SIDECAR_CHALLENGE_TIMEOUT_MS, 20_000, {
    min: 1_000,
  }),
  minContentLength: toInt(process.env.SIDECAR_MIN_CONTENT_LENGTH, 50, { min: 1 }),

  // challenge 未通過時是否再試一次（新 Context，但沿用同 host 的 persona/cookies）
  retryOnChallenge: process.env.SIDECAR_RETRY_ON_CHALLENGE !== '0',

  // 同時開啟的 Chromium Context 上限，以及排隊上限
  maxConcurrency: toInt(process.env.SIDECAR_MAX_CONCURRENCY, 4, { min: 1, max: 16 }),
  maxQueue: toInt(process.env.SIDECAR_MAX_QUEUE, 8, { min: 0, max: 100 }),

  // 記憶體自我保護（MB）：超過時健康檢查會回報 degraded，交由守護進程重啟
  memoryLimitMb: toInt(process.env.SIDECAR_MEMORY_LIMIT_MB, 512, { min: 128 }),

  // 瀏覽器啟動方式：chromium channel 使用完整 Chromium 的新 headless 模式
  headless: process.env.SIDECAR_HEADLESS !== 'false',
  chromeChannel: process.env.SIDECAR_CHROME_CHANNEL || 'chromium',

  // 模擬人類閱讀：每頁至少停頓 2 秒，最多 5 秒（測試可用環境變數縮短）
  minPauseMs,
  maxPauseMs,

  // 只擋媒體；CSS/圖片/字型放行，讓頁面更接近真實瀏覽器
  blockedResourceTypes: ['media'],
  trackerHostPatterns: TRACKER_HOST_PATTERNS,

  // 代理：可選填，未設定時 direct 連線
  // SIDECAR_PROXY_URL：單一代理，格式 http://[user:pass@]host:port
  // SIDECAR_PROXY_POOL：逗號分隔多個代理，用於 per-host 輪換（後續 N2 使用）
  proxyUrl: (() => {
    const raw = process.env.SIDECAR_PROXY_URL?.trim()
    if (!raw) return undefined
    try {
      const url = new URL(raw)
      if (url.protocol !== 'http:' && url.protocol !== 'https:') {
        log('warn', `忽略無效 SIDECAR_PROXY_URL（僅支援 http/https）：${raw}`)
        return undefined
      }
      return raw
    } catch {
      log('warn', `忽略無效 SIDECAR_PROXY_URL：${raw}`)
      return undefined
    }
  })(),

  proxyPool: (() => {
    const raw = process.env.SIDECAR_PROXY_POOL?.trim()
    if (!raw) return undefined
    const pool = raw
      .split(',')
      .map((v) => v.trim())
      .filter(Boolean)
      .filter((v) => {
        try {
          const url = new URL(v)
          return url.protocol === 'http:' || url.protocol === 'https:'
        } catch {
          return false
        }
      })
    return pool.length > 0 ? pool : undefined
  })(),

  version: process.env.npm_package_version || '1.0.0',
}
