//! Playwright Sidecar HTTP 服務。
//!
//! - `GET /render?url=<encoded>[&selector=...]`：回傳瀏覽器渲染後的 HTML
//! - `GET /health`：不觸發渲染，回報瀏覽器、併發與記憶體狀態
//!
//! 僅綁定 127.0.0.1（可用 SIDECAR_HOST 覆寫），預設 port 3001。

import express from 'express'
import { pathToFileURL } from 'node:url'

import { closeBrowser, getBrowser, isBrowserConnected } from './src/browser.js'
import { config } from './src/config.js'
import { getCookieJarSize } from './src/cookies.js'
import { collectFingerprint } from './src/fingerprint.js'
import { log, logError } from './src/logger.js'
import { getPersonaCacheSize } from './src/persona.js'
import { getActiveContexts, getQueueStats, renderPage } from './src/render.js'
import { proxyState } from './src/proxy-state.js'
import {
  deleteSessionState,
  pruneExpiredSessions,
} from './src/session-store.js'

function memorySnapshot() {
  const mem = process.memoryUsage()
  return {
    rssMb: Math.round(mem.rss / 1024 / 1024),
    heapUsedMb: Math.round(mem.heapUsed / 1024 / 1024),
    limitMb: config.memoryLimitMb,
  }
}

export function createApp() {
  const app = express()
  app.disable('x-powered-by')

  app.get('/health', (_req, res) => {
    const memory = memorySnapshot()
    const browserConnected = isBrowserConnected()
    const memoryOk = memory.rssMb < memory.limitMb

    res.json({
      status: browserConnected && memoryOk ? 'ok' : 'degraded',
      uptime: Math.round(process.uptime()),
      browserConnected,
      activeContexts: getActiveContexts(),
      queue: getQueueStats(),
      personaCacheSize: getPersonaCacheSize(),
      cookieJarSize: getCookieJarSize(),
      chromeChannel: config.chromeChannel,
      headless: config.headless,
      proxy: {
        enabled: proxyState.enabled,
        url: proxyState.url,
        effective: proxyState.effectiveUrl(),
      },
      memory,
      version: config.version,
      now: new Date().toISOString(),
    })
  })

  app.get('/fingerprint', async (_req, res) => {
    try {
      res.json(await collectFingerprint())
    } catch (err) {
      logError('(fingerprint)', err.message)
      res.status(500).json({ error: 'fingerprint failed' })
    }
  })

  // 取得目前出口 IP（透過外部 IP 服務）
  // 若 Sidecar 啟用了代理，會透過代理伺服器獲取 IP
  app.get('/egress-ip', async (_req, res) => {
    try {
      const fetchRes = await fetch('https://api.ipify.org?format=json', {
        signal: AbortSignal.timeout(10_000),
      })
      if (!fetchRes.ok) {
        throw new Error(`ipify returned ${fetchRes.status}`)
      }
      const data = await fetchRes.json()
      res.json({ ip: data.ip, proxy: proxyState.effectiveUrl() || null })
    } catch (err) {
      logError('(egress-ip)', err.message)
      res.status(502).json({ error: 'egress-ip fetch failed', detail: err.message })
    }
  })

  // 清除所有 Sidecar session（cookies + localStorage），用於管理後台手動重置
  app.post('/session/clear', async (_req, res) => {
    try {
      await deleteSessionState()
      log('info', 'Sidecar session cleared via API')
      res.json({ cleared: true })
    } catch (err) {
      logError('(session/clear)', err.message)
      res.status(500).json({ error: 'session clear failed' })
    }
  })

  app.get('/render', async (req, res) => {
    const url = typeof req.query.url === 'string' ? req.query.url : ''
    const selector =
      typeof req.query.selector === 'string' && req.query.selector.trim()
        ? req.query.selector.trim()
        : undefined
    const referer =
      typeof req.query.referer === 'string' && req.query.referer.trim()
        ? req.query.referer.trim()
        : undefined

    const startedAt = Date.now()

    try {
      const result = await renderPage(url, { selector, referer })

      // 方便主站除錯，但不影響 HTML 本體格式
      res.set('X-Target-Status', String(result.status))
      res.set('X-Final-Url', encodeURI(result.finalUrl))
      res.set('X-Render-Ms', String(Date.now() - startedAt))
      res.set('X-Content-Found', String(result.contentFound))
      res.set('X-Challenge', String(result.challenge))
      res.set('X-Persona', result.persona)
      if (result.retried) res.set('X-Retry', '1')
      if (result.queueMs !== undefined) {
        res.set('X-Queue-Ms', String(result.queueMs))
      }

      log(
        'info',
        `rendered target_status=${result.status} content_found=${result.contentFound} challenge=${result.challenge} elapsed=${result.elapsedMs}ms url=${result.finalUrl}`,
      )
      res.type('html').send(result.html)
    } catch (err) {
      const status = Number.isInteger(err.status) ? err.status : 500
      // 500 一律回固定訊息，避免內部錯誤細節外洩；4xx/504 可回具體原因
      const message =
        status >= 500 && status !== 504 ? 'internal sidecar error' : err.message

      logError(url || '(missing url)', err.message)
      res.status(status).json({ error: message })
    }
  })

  app.use((_req, res) => {
    res.status(404).json({ error: 'not found' })
  })

  // 最終防線：任何未預期錯誤都不輸出 stack trace
  app.use((err, _req, res, _next) => {
    if (res.headersSent) return
    logError('(middleware)', err.message)
    res.status(500).json({ error: 'internal sidecar error' })
  })

  return app
}

export const app = createApp()

/**
 * 記憶體看門狗：Headless Chromium 長期運行可能持續增長。
 * 超過上限且沒有進行中的 Context 時，主動關閉瀏覽器並以非零碼退出，
 * 交由 pm2 / systemd 重新拉起。
 */
export function startMemoryWatchdog(intervalMs = 30_000) {
  const timer = setInterval(async () => {
    const { rssMb } = memorySnapshot()
    if (rssMb <= config.memoryLimitMb) return

    if (getActiveContexts() > 0) {
      log(
        'warn',
        `rss ${rssMb}MB exceeds limit ${config.memoryLimitMb}MB, but ${getActiveContexts()} contexts are active; deferring restart`,
      )
      return
    }

    log(
      'warn',
      `rss ${rssMb}MB exceeds limit ${config.memoryLimitMb}MB, exiting for supervised restart`,
    )
    await closeBrowser()
    process.exit(1)
  }, intervalMs)

  timer.unref()
  return timer
}

/** DNS 與時區一致性檢查（僅警告，不強制） */
export async function checkDnsAndTimezone() {
  const results = { dns: null, timezone: null }

  // 檢查系統時區
  try {
    results.timezone = Intl.DateTimeFormat().resolvedOptions().timeZone
    log('info', `Sidecar timezone: ${results.timezone}`)
  } catch (err) {
    logError('(dns-timezone)', `timezone check failed: ${err.message}`)
  }

  // 檢查 DNS 解析（嘗試解析一個公開域名）
  try {
    const controller = new AbortController()
    const timeout = setTimeout(() => controller.abort(), 5000)
    const res = await fetch('https://example.com', {
      signal: controller.signal,
      method: 'HEAD',
    })
    clearTimeout(timeout)
    results.dns = 'ok'
    log('info', `Sidecar DNS check: ok (${res.status})`)
  } catch (err) {
    logError('(dns-timezone)', `DNS check failed: ${err.message}`)
  }

  return results
}

export async function start() {
  try {
    await getBrowser()
  } catch (err) {
    // 仍然啟動 HTTP 服務，健康檢查會回報 degraded，由守護進程決定是否重啟
    logError('(startup)', err.message)
  }

  // 啟動 DNS 與時區檢查（僅警告）
  await checkDnsAndTimezone()

  const server = app.listen(config.port, config.host, () => {
    log('info', `listening on http://${config.host}:${config.port}`)
  })

  // 啟動代理設定輪詢（從後端管理後台獲取代理開關與 URL）
  const backendBase = process.env.SIDECAR_BACKEND_URL || 'http://127.0.0.1:8080'
  proxyState.baseUrl = backendBase
  proxyState.start(30_000)
  log('info', `Sidecar proxy polling: ${backendBase}/api/admin/crawl/sidecar/proxy`)

  startMemoryWatchdog()

  return server
}

export function installShutdownHandlers(server) {
  let closing = false

  const shutdown = async (signal) => {
    if (closing) return
    closing = true
    log('info', `${signal} received, shutting down`)

    const forceExit = setTimeout(() => {
      log('warn', 'graceful shutdown timed out, forcing exit')
      process.exit(1)
    }, 10_000)
    forceExit.unref()

    await new Promise((resolve) => server.close(resolve))
    server.closeIdleConnections?.()
    await closeBrowser()

    clearTimeout(forceExit)
    log('info', 'shutdown complete')
    process.exit(0)
  }

  process.on('SIGINT', () => void shutdown('SIGINT'))
  process.on('SIGTERM', () => void shutdown('SIGTERM'))
}

const isMain =
  process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href

if (isMain) {
  const server = await start()
  installShutdownHandlers(server)
}
