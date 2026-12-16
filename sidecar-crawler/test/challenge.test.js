// 純函式測試：challenge 偵測與追蹤器判斷，不啟動瀏覽器。

import test from 'node:test'
import assert from 'node:assert/strict'

import { detectChallengeHtml, isChallengeUrl } from '../src/challenge.js'
import { isTrackerUrl } from '../src/resource-policy.js'

test('detectChallengeHtml 辨識 Cloudflare challenge 頁', () => {
  assert.equal(
    detectChallengeHtml('<html><title>Just a moment...</title></html>'),
    true,
  )
  assert.equal(
    detectChallengeHtml('<div id="challenge-running">Checking your browser</div>'),
    true,
  )
  assert.equal(
    detectChallengeHtml('<script>window._cf_chl_opt = {}</script>'),
    true,
  )
  assert.equal(detectChallengeHtml('<script>window.cf_chl_opt = {}</script>'), true)
})

test('detectChallengeHtml 不誤判正常正文頁', () => {
  assert.equal(
    detectChallengeHtml(
      '<html><body><div id="content">正常的小說正文內容。</div></body></html>',
    ),
    false,
  )
})

test('isChallengeUrl 辨識 challenge-platform 與 Turnstile', () => {
  assert.equal(
    isChallengeUrl('https://example.com/cdn-cgi/challenge-platform/h/b'),
    true,
  )
  assert.equal(isChallengeUrl('https://challenges.cloudflare.com/turnstile'), true)
  assert.equal(isChallengeUrl('https://example.com/chapter/1'), false)
})

test('isTrackerUrl 只攔截已知追蹤/廣告域名', () => {
  assert.equal(
    isTrackerUrl('https://www.google-analytics.com/collect?v=1'),
    true,
  )
  assert.equal(isTrackerUrl('https://doubleclick.net/ad'), true)
  assert.equal(isTrackerUrl('https://example.com/app.js'), false)
  assert.equal(isTrackerUrl('https://cdn.example.com/style.css'), false)
})
