//! 真實環境偽裝：一致的 UA / 語系 / 時區 / 硬體 / WebGL persona。
//!
//! 同一個網站在 persona TTL 內會沿用同一組 persona，
//! 避免每次請求都換 UA 而讓 Cloudflare 覺得可疑。

const PERSONA_TTL_MS = 30 * 60 * 1000
const MAX_CACHED_HOSTS = 200

const CHROME_VERSION = '159.0.0.0'
const CHROME_MAJOR = '159'

const BRANDS = [
  { brand: 'Chromium', version: CHROME_MAJOR },
  { brand: 'Not_A Brand', version: '24' },
  { brand: 'Google Chrome', version: CHROME_MAJOR },
]

const PERSONAS = [
  {
    id: 'windows-11-chrome-zh-tw',
    userAgent: `Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${CHROME_VERSION} Safari/537.36`,
    platform: 'Win32',
    platformName: 'Windows',
    platformVersion: '15.0.0',
    locale: 'zh-TW',
    languages: ['zh-TW', 'zh', 'en-US', 'en'],
    acceptLanguage: 'zh-TW,zh;q=0.9,en-US;q=0.8,en;q=0.7',
    timezoneId: 'Asia/Taipei',
    viewport: { width: 1440, height: 900 },
    hardwareConcurrency: 8,
    deviceMemory: 8,
    webglVendor: 'Google Inc. (NVIDIA)',
    webglRenderer:
      'ANGLE (NVIDIA, NVIDIA GeForce RTX 3060 Direct3D11 vs_5_0 ps_5_0, D3D11)',
  },
  {
    id: 'windows-10-chrome-zh-cn',
    userAgent: `Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${CHROME_VERSION} Safari/537.36`,
    platform: 'Win32',
    platformName: 'Windows',
    platformVersion: '10.0.0',
    locale: 'zh-CN',
    languages: ['zh-CN', 'zh', 'en'],
    acceptLanguage: 'zh-CN,zh;q=0.9,en;q=0.8',
    timezoneId: 'Asia/Shanghai',
    viewport: { width: 1536, height: 864 },
    hardwareConcurrency: 12,
    deviceMemory: 16,
    webglVendor: 'Google Inc. (Intel)',
    webglRenderer:
      'ANGLE (Intel, Intel(R) UHD Graphics 630 Direct3D11 vs_5_0 ps_5_0, D3D11)',
  },
  {
    id: 'macos-chrome-zh-tw',
    userAgent: `Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${CHROME_VERSION} Safari/537.36`,
    platform: 'MacIntel',
    platformName: 'macOS',
    platformVersion: '14.6.0',
    locale: 'zh-TW',
    languages: ['zh-TW', 'zh', 'en-US', 'en'],
    acceptLanguage: 'zh-TW,zh;q=0.9,en-US;q=0.8,en;q=0.7',
    timezoneId: 'Asia/Taipei',
    viewport: { width: 1440, height: 900 },
    hardwareConcurrency: 8,
    deviceMemory: 8,
    webglVendor: 'Google Inc. (Apple)',
    webglRenderer:
      'ANGLE (Apple, ANGLE Metal Renderer: Apple M2, Unspecified Version)',
  },
]

const personaCache = new Map()

function randomInt(min, max) {
  return Math.floor(Math.random() * (max - min + 1)) + min
}

function pick(list) {
  return list[randomInt(0, list.length - 1)]
}

export function getPersona(host) {
  const now = Date.now()

  if (host) {
    const cached = personaCache.get(host)
    if (cached && now - cached.createdAt < PERSONA_TTL_MS) {
      return cached.persona
    }
  }

  const persona = pick(PERSONAS)

  if (host) {
    if (personaCache.size >= MAX_CACHED_HOSTS) {
      const oldest = [...personaCache.entries()].sort(
        (a, b) => a[1].createdAt - b[1].createdAt,
      )[0]
      if (oldest) personaCache.delete(oldest[0])
    }
    personaCache.set(host, { persona, createdAt: now })
  }

  return persona
}

export function getPersonaCacheSize() {
  return personaCache.size
}

export function buildContextOptions(persona) {
  const secChUa = (persona.brands || BRANDS)
    .map((item) => `"${item.brand}";v="${item.version}"`)
    .join(', ')

  return {
    userAgent: persona.userAgent,
    viewport: persona.viewport,
    screen: {
      width: persona.viewport.width,
      height: persona.viewport.height,
    },
    locale: persona.locale,
    timezoneId: persona.timezoneId,
    deviceScaleFactor: 1,
    isMobile: false,
    hasTouch: false,
    colorScheme: 'light',
    extraHTTPHeaders: {
      Accept:
        'text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8',
      'Accept-Language': persona.acceptLanguage,
      'Sec-CH-UA': secChUa,
      'Sec-CH-UA-Mobile': '?0',
      'Sec-CH-UA-Platform': `"${persona.platformName}"`,
      'Upgrade-Insecure-Requests': '1',
    },
  }
}

/**
 * 在 Context 建立後、開啟頁面前注入指紋修正。
 * Playwright 的 addInitScript 會套用到後續所有頁面與 iframe。
 */
export async function applyCamouflage(context, persona) {
  await context.addInitScript(
    (p) => {
      const define = (target, prop, value) => {
        try {
          Object.defineProperty(target, prop, {
            configurable: true,
            get: () => value,
          })
        } catch {
          // 某些屬性可能不可配置，忽略
        }
      }

      define(Navigator.prototype, 'webdriver', undefined)
      define(Navigator.prototype, 'platform', p.platform)
      define(Navigator.prototype, 'vendor', 'Google Inc.')
      define(Navigator.prototype, 'productSub', '20030107')
      define(Navigator.prototype, 'hardwareConcurrency', p.hardwareConcurrency)
      define(Navigator.prototype, 'deviceMemory', p.deviceMemory)
      define(Navigator.prototype, 'maxTouchPoints', 0)
      define(Navigator.prototype, 'languages', p.languages)
      define(Navigator.prototype, 'language', p.languages[0])

      // 讓 outerWidth / outerHeight 與 viewport 一致
      try {
        Object.defineProperty(window, 'outerWidth', {
          configurable: true,
          get: () => window.innerWidth,
        })
        Object.defineProperty(window, 'outerHeight', {
          configurable: true,
          get: () => window.innerHeight + 85,
        })
      } catch {
        // ignore
      }

      // window.chrome
      if (!window.chrome) window.chrome = {}
      if (!window.chrome.runtime) window.chrome.runtime = {}
      if (!window.chrome.app) {
        window.chrome.app = {
          isInstalled: false,
          InstallState: {
            DISABLED: 'disabled',
            INSTALLED: 'installed',
            NOT_INSTALLED: 'not_installed',
          },
          RunningState: {
            CANNOT_RUN: 'cannot_run',
            READY_TO_RUN: 'ready_to_run',
            RUNNING: 'running',
          },
        }
      }

      // userAgentData / client hints：整個覆寫，避免 Chromium 實際 brands 洩漏
      const uaData = {
        brands: p.brands,
        mobile: false,
        platform: p.platformName,
        getHighEntropyValues: async () => ({
          brands: p.brands,
          fullVersionList: p.brands,
          mobile: false,
          platform: p.platformName,
          platformVersion: p.platformVersion,
          architecture: 'x86',
          bitness: '64',
          model: '',
          uaFullVersion: p.uaFullVersion,
          wow64: false,
        }),
      }
      try {
        Object.defineProperty(Navigator.prototype, 'userAgentData', {
          configurable: true,
          get: () => uaData,
        })
      } catch {
        // 若不可覆寫，退回修改現有物件
        if (navigator.userAgentData) {
          try {
            Object.defineProperty(navigator.userAgentData, 'platform', {
              get: () => p.platformName,
            })
            Object.defineProperty(navigator.userAgentData, 'brands', {
              get: () => p.brands,
            })
            Object.defineProperty(navigator.userAgentData, 'mobile', {
              get: () => false,
            })
            navigator.userAgentData.getHighEntropyValues = uaData.getHighEntropyValues
          } catch {
            // ignore
          }
        }
      }

      // permissions 一致性
      try {
        const originalQuery = navigator.permissions.query.bind(
          navigator.permissions,
        )
        navigator.permissions.query = (params) =>
          params && params.name === 'notifications'
            ? Promise.resolve({ state: Notification.permission })
            : originalQuery(params)
      } catch {
        // ignore
      }

      // WebGL vendor / renderer
      const patchWebGL = (proto) => {
        if (!proto) return
        const original = proto.getParameter
        proto.getParameter = function (parameter) {
          if (parameter === 37445) return p.webglVendor
          if (parameter === 37446) return p.webglRenderer
          return original.call(this, parameter)
        }
      }
      patchWebGL(window.WebGLRenderingContext?.prototype)
      patchWebGL(window.WebGL2RenderingContext?.prototype)

      // 網路狀態
      try {
        Object.defineProperty(Navigator.prototype, 'connection', {
          get: () => ({
            effectiveType: '4g',
            rtt: 50,
            downlink: 10,
            saveData: false,
            onchange: null,
          }),
        })
      } catch {
        // ignore
      }

      // 讓 iframe 也帶有 window.chrome
      try {
        const iframe = document.createElement('iframe')
        iframe.style.display = 'none'
        document.documentElement.appendChild(iframe)
        if (iframe.contentWindow && !iframe.contentWindow.chrome) {
          iframe.contentWindow.chrome = window.chrome
        }
        iframe.remove()
      } catch {
        // ignore
      }
    },
    {
      platform: persona.platform,
      platformName: persona.platformName,
      platformVersion: persona.platformVersion,
      languages: persona.languages,
      hardwareConcurrency: persona.hardwareConcurrency,
      deviceMemory: persona.deviceMemory,
      webglVendor: persona.webglVendor,
      webglRenderer: persona.webglRenderer,
      brands: persona.brands || BRANDS,
      uaFullVersion: CHROME_VERSION,
    },
  )
}
