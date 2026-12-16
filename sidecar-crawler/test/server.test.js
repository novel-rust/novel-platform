// Sidecar HTTP 層測試：不啟動 Chromium，只驗證參數驗證、錯誤形狀與健康檢查。
// 執行：npm test

import test from 'node:test'
import assert from 'node:assert/strict'
import request from 'supertest'

import { app } from '../server.js'
import { validateTargetUrl } from '../src/render.js'

test('GET /health 回報狀態且不觸發瀏覽器', async () => {
  const res = await request(app).get('/health')

  assert.equal(res.status, 200)
  assert.equal(typeof res.body.uptime, 'number')
  assert.equal(res.body.queue.concurrency, 4)
  assert.equal(res.body.activeContexts, 0)
  assert.ok(['ok', 'degraded'].includes(res.body.status))
})

test('GET /render 缺少 url → 400', async () => {
  const res = await request(app).get('/render')

  assert.equal(res.status, 400)
  assert.equal(res.body.error, 'url query parameter is required')
})

test('GET /render 私有網段 → 400（SSRF 防護）', async () => {
  const res = await request(app)
    .get('/render')
    .query({ url: 'http://127.0.0.1:8080' })

  assert.equal(res.status, 400)
  assert.match(res.body.error, /private network/)
})

test('GET /render 非 http/https → 400', async () => {
  const res = await request(app)
    .get('/render')
    .query({ url: 'file:///etc/passwd' })

  assert.equal(res.status, 400)
  assert.match(res.body.error, /http\/https/)
})

test('未知路由 → 404 JSON', async () => {
  const res = await request(app).get('/nope')

  assert.equal(res.status, 404)
  assert.equal(res.body.error, 'not found')
})

test('validateTargetUrl 拒絕內網、保留位址與非 HTTP 協定', () => {
  const blocked = [
    'http://localhost/',
    'http://127.0.0.1/',
    'http://[::1]/',
    'http://10.0.0.1/',
    'http://172.16.0.1/',
    'http://192.168.1.1/',
    'http://169.254.169.254/',
    'http://100.64.0.1/',
    'http://198.18.0.1/',
    'file:///etc/passwd',
    'ftp://example.com/file',
  ]

  for (const url of blocked) {
    assert.equal(validateTargetUrl(url).ok, false, `should block ${url}`)
  }
})

test('validateTargetUrl 接受公開 http/https', () => {
  const result = validateTargetUrl('https://example.com/a?b=1')

  assert.equal(result.ok, true)
  assert.equal(result.url, 'https://example.com/a?b=1')
})
