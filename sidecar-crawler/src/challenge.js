//! Cloudflare / Turnstile 偵測與進階處理。
//!
//! 策略：
//! 1. 先辨識 challenge 頁（URL、特定 DOM、關鍵字）。
//! 2. 給 challenge 一點時間自動完成（managed challenge 常見）。
//! 3. 若出現 Turnstile checkbox，以人類滑鼠軌跡點擊。
//! 4. 精準等待正文節點出現，而不是只等頁面載入。

const CHALLENGE_SELECTORS = [
  '#challenge-form',
  '#challenge-running',
  '#challenge-stage',
  '.cf-browser-verification',
  'iframe[src*="challenges.cloudflare.com"]',
  'iframe[src*="turnstile"]',
  'div.cf-turnstile',
]

const CHALLENGE_KEYWORDS = [
  'just a moment',
  'checking your browser',
  'cf-browser-verification',
  'challenge-platform',
  'cf_chl_opt',
  'cf-challenge',
  'checking your browser before accessing',
  'verifying you are human',
  'enable javascript and cookies to continue',
  'attention required! | cloudflare',
  'cf-error-details',
]

function randomInt(min, max) {
  return Math.floor(Math.random() * (max - min + 1)) + min
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms))
}

export function detectChallengeHtml(html) {
  if (!html) return false
  const lowered = html.toLowerCase()
  return CHALLENGE_KEYWORDS.some((keyword) => lowered.includes(keyword))
}

export function isChallengeUrl(rawUrl) {
  if (!rawUrl) return false
  return (
    rawUrl.includes('/cdn-cgi/challenge-platform') ||
    rawUrl.includes('challenges.cloudflare.com')
  )
}

async function isChallengeVisible(page) {
  if (isChallengeUrl(page.url())) return true

  const count = await page
    .locator(CHALLENGE_SELECTORS.join(','))
    .count()
    .catch(() => 0)
  if (count > 0) return true

  // 只在頁面文字很短時檢查關鍵字，避免正常長文誤判
  return page
    .evaluate(() => {
      const text = (document.body?.innerText || '').toLowerCase()
      if (!text || text.length > 5000) return false
      return [
        'just a moment',
        'checking your browser',
        'verifying you are human',
        'enable javascript and cookies',
      ].some((keyword) => text.includes(keyword))
    })
    .catch(() => false)
}

export async function detectChallenge(page) {
  // 只依 DOM / URL / 短頁面文字判斷，不掃整頁 HTML。
  // 已通過 challenge 的頁面可能仍包含 Cloudflare 腳本，掃 HTML 會誤判。
  if (await isChallengeVisible(page)) {
    return { detected: true, type: 'cloudflare' }
  }
  return { detected: false, type: null }
}

async function contentReady(page, selector, minContentLength) {
  return page
    .evaluate(
      ({ selector, min }) => {
        if (!selector) {
          const text = (document.body.innerText || document.body.textContent || '').trim()
          return text.length >= min
        }

        // 列表頁的 selector 可能命中多個節點（例如 `.mulu_list li a`）。
        // 只看第一個節點會把「第一卷」這種短標題誤判為內容不足，
        // 因此改為累加所有匹配節點的文字長度。
        const elements = document.querySelectorAll(selector)
        if (elements.length === 0) return false

        let total = 0
        for (const element of elements) {
          const text = (element.innerText || element.textContent || '').trim()
          total += text.length
          if (total >= min) return true
        }
        return false
      },
      { selector: selector || null, min: minContentLength },
    )
    .catch(() => false)
}

/**
 * 精準等待正文節點：節點存在且文字長度達門檻才算完成。
 * 這比 `waitForSelector` 更適合小說站，因為節點可能先出現但內容非同步填充。
 */
export async function waitForContent(
  page,
  selector,
  { timeoutMs = 12_000, minContentLength = 50 } = {},
) {
  const deadline = Date.now() + timeoutMs
  while (Date.now() < deadline) {
    if (await contentReady(page, selector, minContentLength)) return true
    await sleep(randomInt(250, 500))
  }
  return false
}

async function clickTurnstile(page) {
  const frames = page
    .frames()
    .filter((frame) => /challenges\.cloudflare\.com|turnstile/i.test(frame.url()))

  for (const frame of frames) {
    try {
      const checkbox = frame
        .locator('input[type="checkbox"], [role="checkbox"], .cb-c')
        .first()
      const box = await checkbox.boundingBox({ timeout: 1_000 })
      if (!box) continue

      const x = box.x + box.width / 2 + randomInt(-3, 3)
      const y = box.y + box.height / 2 + randomInt(-3, 3)
      await page.mouse.move(x, y, { steps: randomInt(5, 12) })
      await sleep(randomInt(120, 320))
      await page.mouse.click(x, y)
      await sleep(randomInt(800, 1_600))
      return true
    } catch {
      // 換下一個 frame
    }
  }

  // 找不到 checkbox 時，點擊 Turnstile iframe 的左側（勾選框通常在此）
  try {
    const iframe = page
      .locator(
        'iframe[src*="challenges.cloudflare.com"], iframe[src*="turnstile"]',
      )
      .first()
    const box = await iframe.boundingBox({ timeout: 1_000 })
    if (!box) return false

    const x = box.x + Math.min(28, box.width * 0.18)
    const y = box.y + box.height / 2
    await page.mouse.move(x, y, { steps: randomInt(5, 10) })
    await sleep(randomInt(150, 350))
    await page.mouse.click(x, y)
    return true
  } catch {
    return false
  }
}

/**
 * 嘗試通過 challenge。回傳是否已離開 challenge 或已取得正文。
 */
export async function solveChallenge(
  page,
  { timeoutMs = 15_000, selector, minContentLength = 50 } = {},
) {
  const deadline = Date.now() + timeoutMs
  let lastClickAt = 0

  await sleep(randomInt(1_200, 2_600))

  while (Date.now() < deadline) {
    if (await contentReady(page, selector, minContentLength)) return true
    if (!(await isChallengeVisible(page))) return true

    if (Date.now() - lastClickAt > 3_500) {
      await clickTurnstile(page)
      lastClickAt = Date.now()
    }

    await sleep(randomInt(500, 1_000))
  }

  return false
}
