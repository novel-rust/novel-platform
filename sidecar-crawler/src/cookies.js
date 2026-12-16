//! 極簡 Cloudflare clearance cookie jar。
//!
//! 每個請求仍是獨立 Context，但會選擇性重用 `cf_clearance` / `__cf_bm` 等
//! Cloudflare 通行 cookie，避免每次都被要求重新驗證。
//! 只存在記憶體、有 TTL 與 host 數量上限，不落地。

const COOKIE_TTL_MS = 30 * 60 * 1000
const MAX_HOSTS = 200

const CLOUDFLARE_COOKIE_NAMES = new Set([
  'cf_clearance',
  '__cf_bm',
  '__cfduid',
  'cf_chl_2',
  'cf_chl_prog',
  'cf_chl_rc_ni',
])

const store = new Map()

export function getCookies(host) {
  if (!host) return []
  const entry = store.get(host)
  if (!entry) return []

  if (Date.now() - entry.savedAt > COOKIE_TTL_MS) {
    store.delete(host)
    return []
  }

  return entry.cookies
}

export function saveCookies(host, cookies) {
  if (!host || !Array.isArray(cookies)) return

  const filtered = cookies.filter((cookie) =>
    CLOUDFLARE_COOKIE_NAMES.has(cookie.name),
  )
  if (filtered.length === 0) return

  if (store.size >= MAX_HOSTS) {
    const oldest = [...store.entries()].sort(
      (a, b) => a[1].savedAt - b[1].savedAt,
    )[0]
    if (oldest) store.delete(oldest[0])
  }

  store.set(host, { cookies: filtered, savedAt: Date.now() })
}

export function getCookieJarSize() {
  return store.size
}

export function clearCookies() {
  store.clear()
}
