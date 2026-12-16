// 佇列上限測試：MAX_CONCURRENCY=1、MAX_QUEUE=0 時，第二個請求應立即 429。
// 獨立檔案以在動態 import 前設定專屬環境變數。

import test, { after } from 'node:test'
import assert from 'node:assert/strict'
import http from 'node:http'

process.env.SIDECAR_MIN_PAUSE_MS = '0'
process.env.SIDECAR_MAX_PAUSE_MS = '0'
process.env.SIDECAR_MAX_CONCURRENCY = '1'
process.env.SIDECAR_MAX_QUEUE = '0'
process.env.SIDECAR_ALLOW_PRIVATE_HOSTS = '1'
process.env.SIDECAR_CONTENT_WAIT_MS = '1000'
process.env.SIDECAR_MIN_CONTENT_LENGTH = '1'
process.env.SIDECAR_RETRY_ON_CHALLENGE = '0'

const { renderPage } = await import('../src/render.js')
const { closeBrowser } = await import('../src/browser.js')

function startFixtureServer() {
  const server = http.createServer((_req, res) => {
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
    res.end('<html><body><div id="content">佇列測試正文</div></body></html>')
  })
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => resolve(server))
  })
}

after(async () => {
  await closeBrowser()
})

test('併發已滿且無排隊空間時回 429', async (t) => {
  const server = await startFixtureServer()
  t.after(() => server.close())

  const { port } = server.address()
  const url = `http://127.0.0.1:${port}/page`

  const first = renderPage(url)
  await new Promise((resolve) => setTimeout(resolve, 20))

  await assert.rejects(
    () => renderPage(url),
    (err) => err.status === 429 && /queue is full/.test(err.message),
  )

  await first
})
