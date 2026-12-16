//! 單頁渲染：獨立 Context、真實環境偽裝、精準正文等待、Turnstile 處理。
//! 併發上限與排隊由 p-limit 控制，避免大量 Chromium Context 耗盡記憶體。

import pLimit from 'p-limit'

import { getBrowser } from './browser.js'
import { config } from './config.js'
import {
  detectChallenge,
  solveChallenge,
  waitForContent,
} from './challenge.js'
import { getCookies, saveCookies } from './cookies.js'
import { getSessionState, saveSessionState } from './session-store.js'
import { log } from './logger.js'
import {
  applyCamouflage,
  buildContextOptions,
  getPersona,
} from './persona.js'
import { shouldBlockRequest } from './resource-policy.js'
import { proxyState } from './proxy-state.js'

const limiter = pLimit(config.maxConcurrency)
let activeContexts = 0

export function getActiveContexts() {
  return activeContexts
}

export function getQueueStats() {
  return {
    active: limiter.activeCount,
    pending: limiter.pendingCount,
    concurrency: config.maxConcurrency,
  }
}

// ---------------------------------------------------------------------------
// URL 驗證（SSRF 防護）
// ---------------------------------------------------------------------------

function isPrivateHost(hostname) {
  const host = hostname.toLowerCase().replace(/^\[|\]$/g, '')

  if (host === 'localhost' || host.endsWith('.localhost')) return true
  if (host.endsWith('.local') || host.endsWith('.internal')) return true
  if (host === '::1' || host === '0:0:0:0:0:0:0:1') return true

  // IPv6 ULA (fc00::/7) 與 link-local (fe80::/10)
  if (host.startsWith('fc') || host.startsWith('fd') || host.startsWith('fe80')) {
    return true
  }

  // IPv4-mapped IPv6（例如 ::ffff:127.0.0.1）
  if (host.startsWith('::ffff:')) return true

  const v4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(host)
  if (!v4) return false

  const [a, b] = [Number(v4[1]), Number(v4[2])]
  if (a === 0 || a === 10 || a === 127) return true
  if (a === 169 && b === 254) return true
  if (a === 172 && b >= 16 && b <= 31) return true
  if (a === 192 && b === 168) return true
  if (a === 100 && b >= 64 && b <= 127) return true
  if (a === 198 && (b === 18 || b === 19)) return true

  return false
}

/**
 * 僅允許公開的 http/https 位址。
 * 注意：此檢查在解析網域名稱前完成，無法完全防禦 DNS rebinding；
 * Sidecar 只綁定 127.0.0.1，且由受信任的主站呼叫，風險已受控。
 */
export function validateTargetUrl(rawUrl) {
  if (typeof rawUrl !== 'string' || !rawUrl.trim()) {
    return { ok: false, reason: 'url query parameter is required' }
  }

  let parsed
  try {
    parsed = new URL(rawUrl.trim())
  } catch {
    return { ok: false, reason: 'invalid url' }
  }

  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    return { ok: false, reason: 'only http/https urls are allowed' }
  }

  // SIDECAR_ALLOW_PRIVATE_HOSTS 僅供測試使用，正式環境絕不可設定
  if (
    process.env.SIDECAR_ALLOW_PRIVATE_HOSTS !== '1' &&
    isPrivateHost(parsed.hostname)
  ) {
    return { ok: false, reason: 'private network urls are not allowed' }
  }

  return { ok: true, url: parsed.toString() }
}

// ---------------------------------------------------------------------------
// 工具
// ---------------------------------------------------------------------------

function httpError(status, message) {
  const err = new Error(message)
  err.status = status
  return err
}

function randomInt(min, max) {
  return Math.floor(Math.random() * (max - min + 1)) + min
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

// 三次貝茲曲線：計算 t 時的點（t ∈ [0,1]）
function bezierPoint(t, p0, p1, p2, p3) {
  const c = 1 - t
  return {
    x: c * c * c * p0.x + 3 * c * c * t * p1.x + 3 * c * t * t * p2.x + t * t * t * p3.x,
    y: c * c * c * p0.y + 3 * c * c * t * p1.y + 3 * c * t * t * p2.y + t * t * t * p3.y,
  }
}

// 生成 Bezier 曲線上的點序列
function bezierPath(p0, p1, p2, p3, segments = 10) {
  const points = []
  for (let i = 0; i <= segments; i += 1) {
    points.push(bezierPoint(i / segments, p0, p1, p2, p3))
  }
  return points
}

/**
 * 只接受 same-origin、http/https 的 Referer；其他一律忽略。
 * Rust 端已做同源檢查，這裡再防一層。
 */
function normalizeReferer(rawReferer, targetUrl) {
  if (!rawReferer) return undefined
  try {
    const referer = new URL(rawReferer)
    const target = new URL(targetUrl)
    if (referer.protocol !== 'http:' && referer.protocol !== 'https:') {
      return undefined
    }
    if (referer.origin !== target.origin) return undefined
    return referer.toString()
  } catch {
    return undefined
  }
}

function withTimeout(promise, ms) {
  let timer
  const timeout = new Promise((_, reject) => {
    timer = setTimeout(
      () => reject(httpError(504, `render timed out after ${ms}ms`)),
      ms,
    )
  })
  // 避免 timeout 後原 promise 的 rejection 變成 unhandled
  promise.catch(() => {})
  return Promise.race([promise, timeout]).finally(() => clearTimeout(timer))
}

// ---------------------------------------------------------------------------
// 渲染流程
// ---------------------------------------------------------------------------

async function simulateHumanReading(page) {
  const viewport = page.viewportSize() || { width: 1366, height: 768 }

  // 隨機滑鼠移動（Bezier 曲線，軌跡更自然）
  const moves = randomInt(3, 6)
  let currentX = randomInt(20, Math.max(21, viewport.width - 20))
  let currentY = randomInt(20, Math.max(21, viewport.height - 20))
  for (let i = 0; i < moves; i += 1) {
    const targetX = randomInt(20, Math.max(21, viewport.width - 20))
    const targetY = randomInt(20, Math.max(21, viewport.height - 20))

    // Bezier 控制點：讓軌跡呈曲線，避免直線機械感
    const cp1 = {
      x: currentX + randomInt(-250, 250),
      y: currentY + randomInt(-120, 120),
    }
    const cp2 = {
      x: targetX + randomInt(-250, 250),
      y: targetY + randomInt(-120, 120),
    }

    const points = bezierPath(
      { x: currentX, y: currentY },
      cp1,
      cp2,
      { x: targetX, y: targetY },
      randomInt(6, 14),
    )

    for (const pt of points) {
      await page.mouse.move(Math.round(pt.x), Math.round(pt.y)).catch(() => {})
      await sleep(randomInt(15, 50))
    }

    currentX = targetX
    currentY = targetY
    await sleep(randomInt(80, 240))

    // 偶爾長時間停頓（模擬閱讀），機率約 30%
    if (Math.random() < 0.3) {
      await sleep(randomInt(5000, 15000))
    }

    // 偶爾模擬標籤頁隱藏/顯示（visibilitychange），機率約 10%
    if (Math.random() < 0.1) {
      await page
        .evaluate(() => {
          Object.defineProperty(document, 'hidden', { value: true })
          document.dispatchEvent(new Event('visibilitychange'))
        })
        .catch(() => {})
      await sleep(randomInt(1000, 3000))
      await page
        .evaluate(() => {
          Object.defineProperty(document, 'hidden', { value: false })
          document.dispatchEvent(new Event('visibilitychange'))
        })
        .catch(() => {})
    }
  }

  // 變速滾動（使用 mouse.wheel 模擬真實滑鼠滾輪，deltaY 與間隔皆隨機）
  const scrollSteps = randomInt(3, 8)
  let scrolledY = 0
  const maxScroll = randomInt(400, 1200)
  for (let i = 0; i < scrollSteps; i += 1) {
    // 剩餘可滾動距離
    const remaining = maxScroll - scrolledY
    if (remaining <= 0) break

    // 本次滾動距離：隨機，且不超過剩餘距離
    const delta = Math.min(
      randomInt(80, 400) * (i < scrollSteps - 1 ? 1 : 0.5),
      remaining,
    )
    scrolledY += delta

    // 偶爾反向滾動（回滾），機率約 15%
    const actualDelta = Math.random() < 0.15 ? -delta : delta

    await page.mouse.wheel(0, actualDelta).catch(() => {})
    // 間隔時間隨機：快慢交替
    await sleep(randomInt(80, 300))
  }

  // 2~5 秒隨機停頓，讓 JS 與 lazy-load 完成
  await sleep(randomInt(config.minPauseMs, config.maxPauseMs))
}

async function renderInContext(context, targetUrl, selector, referer) {
  const page = await context.newPage()
  page.setDefaultNavigationTimeout(config.navTimeoutMs)
  page.setDefaultTimeout(config.navTimeoutMs)

  // 只擋媒體與追蹤器；CSS/圖片/字型放行
  await page.route('**/*', (route) => {
    if (shouldBlockRequest(route.request())) {
      return route.abort()
    }
    return route.continue()
  })

  // Warm-up：若有 referer，先造訪來源頁（如章節列表），再進目標頁，
  // 讓 Referer 與瀏覽行為更自然
  if (referer) {
    try {
      await page.goto(referer, {
        waitUntil: 'domcontentloaded',
        timeout: config.navTimeoutMs,
      })
      await sleep(randomInt(800, 2000))
    } catch {
      // referer 載入失敗不影響主流程，繼續進目標頁
    }
  }

  const response = await page.goto(targetUrl, {
    waitUntil: 'domcontentloaded',
    timeout: config.navTimeoutMs,
    referer,
  })

  // 給 JS challenge / lazy content 一點啟動時間
  await sleep(randomInt(250, 800))

  let challenge = await detectChallenge(page)
  let challengeActive = challenge.detected
  if (challengeActive) {
    log('warn', `challenge detected (${challenge.type}) ${targetUrl}`)
    await solveChallenge(page, {
      timeoutMs: config.challengeTimeoutMs,
      selector,
      minContentLength: config.minContentLength,
    })
    challengeActive = (await detectChallenge(page)).detected
  }

  let contentFound = false

  if (challengeActive) {
    // 頑固 challenge：快速收尾，不要把整個 render timeout 花在這裡，
    // 讓上層有剩餘預算用新 Context 重試一次。
    await sleep(randomInt(800, 1_500))
    contentFound = await waitForContent(page, selector, {
      timeoutMs: 3_000,
      minContentLength: config.minContentLength,
    })
  } else {
    await simulateHumanReading(page)

    // 精準等待正文節點出現且文字達門檻
    contentFound = await waitForContent(page, selector, {
      timeoutMs: config.contentWaitTimeoutMs,
      minContentLength: config.minContentLength,
    })

    // 有些站點要滾動後才載入正文，再給一次較短的等待
    if (!contentFound) {
      await sleep(randomInt(800, 1_600))
      contentFound = await waitForContent(page, selector, {
        timeoutMs: Math.min(3_000, config.contentWaitTimeoutMs),
        minContentLength: config.minContentLength,
      })
    }
  }

  const html = await page.content()
  // 有正文就優先採用；只有「沒正文且 DOM 仍是 challenge」才算 challenge。
  // 不掃整頁 HTML，避免已通過頁面的殘留 Cloudflare 腳本造成誤判。
  const finalChallenge =
    !contentFound && (await detectChallenge(page)).detected

  return {
    html,
    status: response ? response.status() : 0,
    finalUrl: page.url(),
    challenge: finalChallenge,
    contentFound,
  }
}

async function renderOnce(browser, targetUrl, selector, host, deadline, referer) {
  const persona = getPersona(host)
  const proxyUrl = proxyState.effectiveUrl()
  const contextOptions = buildContextOptions(persona)
  if (proxyUrl) {
    contextOptions.proxy = { server: proxyUrl }
  }

  // 載入該 host 的 storageState（cookies + localStorage），避免每次都從頭驗證
  const storedState = await getSessionState(host)
  if (storedState) {
    contextOptions.storageState = storedState
  }

  const context = await browser.newContext(contextOptions)

  try {
    // 若已從 storageState 載入 cookie，則不再重複從記憶體 cookie jar 加入
    // （避免 cf_clearance 等 Cloudflare cookie 重複）
    const hasStoredState = Boolean(contextOptions.storageState)
    if (!hasStoredState) {
      const cookies = getCookies(host)
      if (cookies.length > 0) {
        await context.addCookies(cookies).catch(() => {})
      }
    }

    // 必須在 newPage / goto 前注入
    await applyCamouflage(context, persona)

    activeContexts += 1
    try {
      const remaining = Math.max(5_000, deadline - Date.now())
      const result = await withTimeout(
        renderInContext(context, targetUrl, selector, referer),
        Math.min(config.renderTimeoutMs, remaining),
      )

      if (result.contentFound && !result.challenge) {
        const allCookies = await context.cookies().catch(() => [])
        saveCookies(host, allCookies)

        // 保存完整的 storageState（cookies + localStorage），供下次請求重用
        try {
          const state = await context.storageState()
          await saveSessionState(host, state)
        } catch {
          // 忽略儲存失敗，不影響主要流程
        }
      }

      return { ...result, persona: persona.id }
    } finally {
      activeContexts -= 1
    }
  } finally {
    await context.close().catch(() => {})
  }
}

/**
 * 渲染單一 URL，回傳
 * `{ html, status, finalUrl, challenge, contentFound, persona, elapsedMs, retried }`。
 * 每次呼叫建立獨立無痕 Context，結束（含逾時）一定關閉。
 */
export async function renderPage(rawUrl, { selector, referer } = {}) {
  const validation = validateTargetUrl(rawUrl)
  if (!validation.ok) throw httpError(400, validation.reason)

  const safeReferer = normalizeReferer(referer, validation.url)

  if (
    limiter.activeCount + limiter.pendingCount >=
    config.maxConcurrency + config.maxQueue
  ) {
    throw httpError(429, 'sidecar queue is full, retry later')
  }

  const queuedAt = Date.now()

  return limiter(async () => {
    const browser = await getBrowser()
    const host = new URL(validation.url).hostname
    const startedAt = Date.now()
    const deadline = startedAt + config.renderTimeoutMs
    // 沒有足夠預算時不要啟動註定失敗的重試
    const retryReserveMs = Math.min(15_000, config.renderTimeoutMs - 5_000)

    let first
    try {
      first = await renderOnce(
        browser,
        validation.url,
        selector,
        host,
        deadline,
        safeReferer,
      )
    } catch (err) {
      // 第一次發生導航/逾時錯誤時，若預算足夠再試一次
      if (config.retryOnChallenge && Date.now() < deadline - retryReserveMs) {
        log(
          'warn',
          `render failed, retrying once: ${validation.url} (${err.message})`,
        )
        await sleep(randomInt(1_500, 3_000))
        try {
          const second = await renderOnce(
            browser,
            validation.url,
            selector,
            host,
            deadline,
            safeReferer,
          )
          return {
            ...second,
            elapsedMs: Date.now() - startedAt,
            queueMs: startedAt - queuedAt,
            retried: true,
          }
        } catch (retryErr) {
          log(
            'warn',
            `retry failed, returning original error: ${retryErr.message}`,
          )
          throw err
        }
      }
      throw err
    }

    if (
      config.retryOnChallenge &&
      (!first.contentFound || first.challenge) &&
      Date.now() < deadline - retryReserveMs
    ) {
      log(
        'warn',
        `challenge or empty content, retrying once: ${validation.url}`,
      )
      await sleep(randomInt(1_500, 3_000))
      try {
        const second = await renderOnce(
          browser,
          validation.url,
          selector,
          host,
          deadline,
          safeReferer,
        )
        return {
          ...second,
          elapsedMs: Date.now() - startedAt,
          queueMs: startedAt - queuedAt,
          retried: true,
        }
      } catch (retryErr) {
        // 重試失敗時回傳第一次的結果（可能是 challenge HTML），
        // 讓主站能取得 X-Challenge 並快速判定失敗。
        log('warn', `retry failed, returning first result: ${retryErr.message}`)
        return {
          ...first,
          elapsedMs: Date.now() - startedAt,
          queueMs: startedAt - queuedAt,
          retried: false,
        }
      }
    }

    return {
      ...first,
      elapsedMs: Date.now() - startedAt,
      queueMs: startedAt - queuedAt,
    }
  })
}
