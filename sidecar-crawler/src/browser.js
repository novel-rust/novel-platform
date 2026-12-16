//! 全域唯一 Chromium 實例（避免每次請求冷啟動）。
//! 崩潰後由下一次 getBrowser() 自動重建。

import { chromium } from 'playwright-extra'
import StealthPlugin from 'puppeteer-extra-plugin-stealth'

import { config } from './config.js'
import { log } from './logger.js'

// 抹除 `navigator.webdriver` 等自動化指紋。
// 停用會覆蓋 persona 的 evasion，改由 persona.js 統一控制 UA/語系/硬體/WebGL。
const stealth = StealthPlugin()
stealth.enabledEvasions.delete('user-agent-override')
stealth.enabledEvasions.delete('navigator.languages')
stealth.enabledEvasions.delete('navigator.hardwareConcurrency')
stealth.enabledEvasions.delete('webgl.vendor')
chromium.use(stealth)

let browser = null
let launching = null

/**
 * 取得（必要時啟動）共用 Browser。
 * 以 launching 去重，避免併發請求同時啟動多個 Chromium。
 */
export async function getBrowser() {
  if (browser && browser.isConnected()) return browser
  if (launching) return launching

  launching = chromium
    .launch({
      ...(config.chromeChannel ? { channel: config.chromeChannel } : {}),
      headless: config.headless,
      // 移除 Playwright 預設的 --enable-automation，降低自動化特徵
      ignoreDefaultArgs: ['--enable-automation'],
      args: [
        '--no-sandbox',
        '--disable-dev-shm-usage',
        // 不要用 --disable-gpu，讓 WebGL 可用（SwiftShader）
        '--enable-unsafe-swiftshader',
        '--disable-blink-features=AutomationControlled',
        '--force-webrtc-ip-handling-policy=disable_non_proxied_udp',
        '--disable-background-networking',
        '--disable-background-timer-throttling',
        '--disable-renderer-backgrounding',
        '--disable-ipc-flooding-protection',
        '--disable-default-apps',
        '--disable-extensions',
        '--disable-sync',
        '--metrics-recording-only',
        '--mute-audio',
        '--no-first-run',
      ],
    })
    .then((instance) => {
      browser = instance
      instance.on('disconnected', () => {
        if (browser === instance) browser = null
        log('warn', 'chromium disconnected, will relaunch on next request')
      })
      log(
        'info',
        `chromium launched (channel=${config.chromeChannel || 'default'}, headless=${config.headless}, version=${instance.version()})`,
      )
      return instance
    })
    .catch((err) => {
      log('error', `chromium launch failed: ${err.message}`)
      throw err
    })
    .finally(() => {
      launching = null
    })

  return launching
}

export function isBrowserConnected() {
  return Boolean(browser && browser.isConnected())
}

/** 關閉 Browser（優雅關閉 / 測試用）。 */
export async function closeBrowser() {
  const instance = browser
  browser = null
  launching = null
  if (!instance) return
  try {
    await instance.close()
    log('info', 'chromium closed')
  } catch (err) {
    log('warn', `chromium close failed: ${err.message}`)
  }
}
