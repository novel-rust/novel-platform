// 指紋自檢測試：確認 stealth + persona 的關鍵欄位。

import test, { after } from 'node:test'
import assert from 'node:assert/strict'

const { collectFingerprint } = await import('../src/fingerprint.js')
const { closeBrowser } = await import('../src/browser.js')

after(async () => {
  await closeBrowser()
})

test('collectFingerprint 回傳一致的偽裝指紋', async () => {
  const fp = await collectFingerprint()

  assert.ok(fp.persona, 'persona id should exist')
  assert.ok(fp.webdriver == null, 'navigator.webdriver should be hidden')
  assert.match(fp.userAgent, /Chrome\//)
  assert.ok(fp.platform, 'platform should not be empty')
  assert.ok(Array.isArray(fp.languages) && fp.languages.length > 0)
  assert.ok(fp.screen.width > 0)
  assert.equal(fp.screen.width, fp.viewport.width)
  assert.ok(fp.webglVendor, 'webglVendor should be present')
  assert.ok(fp.webglRenderer, 'webglRenderer should be present')
  assert.equal(fp.chrome, true)
  assert.equal(fp.chromeRuntime, true)
  assert.ok(fp.userAgentData, 'userAgentData should be present')
  assert.ok(fp.userAgentData.brands.length > 0)
  assert.ok(fp.timezone, 'timezone should be present')
  assert.ok(fp.outer.width > 0)
  assert.ok(fp.outer.height > 0)
})
