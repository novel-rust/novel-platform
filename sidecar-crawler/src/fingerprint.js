//! 指紋自檢：回傳目前 Chromium + persona 的關鍵反偵測欄位。
//! 僅供本機除錯與驗證，不參與爬取流程。

import http from 'node:http'

import { getBrowser } from './browser.js'
import { applyCamouflage, buildContextOptions, getPersona } from './persona.js'

function startFingerprintServer() {
  return new Promise((resolve) => {
    const server = http.createServer((_req, res) => {
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
      res.end('<!doctype html><html><body></body></html>')
    })
    server.listen(0, '127.0.0.1', () => resolve(server))
  })
}

export async function collectFingerprint() {
  const browser = await getBrowser()
  const persona = getPersona(undefined)
  const context = await browser.newContext(buildContextOptions(persona))
  // localhost 是 secure context，navigator.userAgentData 才會存在
  const server = await startFingerprintServer()

  try {
    await applyCamouflage(context, persona)
    const page = await context.newPage()
    const { port } = server.address()
    await page.goto(`http://127.0.0.1:${port}/`, {
      waitUntil: 'domcontentloaded',
    })

    const data = await page.evaluate(() => {
      const canvas = document.createElement('canvas')
      const gl = canvas.getContext('webgl')
      const debug = gl && gl.getExtension('WEBGL_debug_renderer_info')

      return {
        webdriver: navigator.webdriver,
        userAgent: navigator.userAgent,
        platform: navigator.platform,
        languages: navigator.languages ? Array.from(navigator.languages) : [],
        hardwareConcurrency: navigator.hardwareConcurrency,
        deviceMemory: navigator.deviceMemory,
        timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
        screen: { width: screen.width, height: screen.height },
        viewport: { width: innerWidth, height: innerHeight },
        outer: { width: outerWidth, height: outerHeight },
        plugins: navigator.plugins ? navigator.plugins.length : 0,
        mimeTypes: navigator.mimeTypes ? navigator.mimeTypes.length : 0,
        chrome: Boolean(window.chrome),
        chromeRuntime: Boolean(window.chrome && window.chrome.runtime),
        notificationPermission: Notification.permission,
        webglVendor: debug
          ? gl.getParameter(debug.UNMASKED_VENDOR_WEBGL)
          : null,
        webglRenderer: debug
          ? gl.getParameter(debug.UNMASKED_RENDERER_WEBGL)
          : null,
        userAgentData: navigator.userAgentData
          ? {
              brands: Array.from(navigator.userAgentData.brands || []),
              platform: navigator.userAgentData.platform,
              mobile: navigator.userAgentData.mobile,
            }
          : null,
        connection: navigator.connection
          ? navigator.connection.effectiveType
          : null,
      }
    })

    return { persona: persona.id, ...data }
  } finally {
    await context.close().catch(() => {})
    await new Promise((resolve) => server.close(resolve))
  }
}
