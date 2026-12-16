// 真瀏覽器整合測試：JS 執行、資源策略、精準正文等待、challenge 處理、併發上限。
// 僅在測試中放行 127.0.0.1，正式環境不可設定 SIDECAR_ALLOW_PRIVATE_HOSTS。

import test, { after } from 'node:test'
import assert from 'node:assert/strict'
import http from 'node:http'

process.env.SIDECAR_MIN_PAUSE_MS = '0'
process.env.SIDECAR_MAX_PAUSE_MS = '50'
process.env.SIDECAR_MAX_CONCURRENCY = '4'
process.env.SIDECAR_ALLOW_PRIVATE_HOSTS = '1'
process.env.SIDECAR_CONTENT_WAIT_MS = '1500'
process.env.SIDECAR_CHALLENGE_TIMEOUT_MS = '4000'
process.env.SIDECAR_MIN_CONTENT_LENGTH = '10'
process.env.SIDECAR_RETRY_ON_CHALLENGE = '0'

const { getActiveContexts, renderPage } = await import('../src/render.js')
const { closeBrowser } = await import('../src/browser.js')

const hits = { page: 0, image: 0, style: 0, media: 0 }
let lastReferer = null

function startFixtureServer() {
  const server = http.createServer((req, res) => {
    if (req.url === '/page') {
      hits.page += 1
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
      res.end(`<!doctype html>
        <html>
          <head><link rel="stylesheet" href="/style.css"></head>
          <body>
            <div id="content">本地測試正文，長度足以通過正文檢查。</div>
            <img src="/image.png" alt="allowed">
            <video src="/media.mp4"></video>
            <script>
              document.body.dataset.js = 'ran'
              document.body.dataset.webgl = String(
                !!document.createElement('canvas').getContext('webgl')
              )
            </script>
          </body>
        </html>`)
      return
    }

    if (req.url === '/delayed') {
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
      res.end(`<!doctype html><html><body>
        <div id="content"></div>
        <script>
          setTimeout(() => {
            document.querySelector('#content').textContent =
              '延遲載入正文，必須等到節點出現且文字足夠才算完成。'
          }, 700)
        </script>
      </body></html>`)
      return
    }

    if (req.url === '/challenge') {
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
      res.end(`<!doctype html><html><body>
        <div id="challenge-running">Just a moment...</div>
        <script>
          setTimeout(() => {
            document.body.innerHTML =
              '<div id="content">通過 challenge 後取得的正文，長度足以通過檢查。</div>'
          }, 900)
        </script>
      </body></html>`)
      return
    }

    if (req.url === '/referer-page') {
      lastReferer = req.headers.referer || null
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
      res.end(`<!doctype html><html><body>
        <div id="content">Referer 測試正文，長度足以通過正文檢查。</div>
      </body></html>`)
      return
    }

    if (req.url === '/empty') {
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' })
      res.end('<!doctype html><html><body><p>沒有正文節點</p></body></html>')
      return
    }

    if (req.url === '/image.png') {
      hits.image += 1
      res.writeHead(200, { 'content-type': 'image/png' })
      res.end(Buffer.from([0x89, 0x50, 0x4e, 0x47]))
      return
    }

    if (req.url === '/style.css') {
      hits.style += 1
      res.writeHead(200, { 'content-type': 'text/css' })
      res.end('body { color: red; }')
      return
    }

    if (req.url === '/media.mp4') {
      hits.media += 1
      res.writeHead(200, { 'content-type': 'video/mp4' })
      res.end(Buffer.alloc(16))
      return
    }

    res.writeHead(404)
    res.end('not found')
  })

  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => resolve(server))
  })
}

after(async () => {
  await closeBrowser()
})

test('renderPage 執行 JS、放行 CSS/圖片、阻擋媒體、結束後關閉 Context', async (t) => {
  const server = await startFixtureServer()
  t.after(() => server.close())

  const { port } = server.address()
  const result = await renderPage(`http://127.0.0.1:${port}/page`, {
    selector: '#content',
  })

  assert.equal(result.status, 200)
  assert.match(result.html, /本地測試正文/)
  assert.match(result.html, /data-js="ran"/)
  assert.match(result.html, /data-webgl="true"/)
  assert.equal(result.contentFound, true)
  assert.equal(result.challenge, false)

  // 新策略：CSS/圖片放行，媒體仍阻擋
  assert.ok(hits.image >= 1, '圖片應被放行')
  assert.ok(hits.style >= 1, 'CSS 應被放行')
  assert.equal(hits.media, 0, '媒體請求應被阻斷')

  assert.equal(getActiveContexts(), 0)
})

test('renderPage 會等待延遲出現的正文節點', async (t) => {
  const server = await startFixtureServer()
  t.after(() => server.close())

  const { port } = server.address()
  const result = await renderPage(`http://127.0.0.1:${port}/delayed`, {
    selector: '#content',
  })

  assert.equal(result.contentFound, true)
  assert.match(result.html, /延遲載入正文/)
  assert.equal(getActiveContexts(), 0)
})

test('renderPage 能通過非互動式 challenge 並取得正文', async (t) => {
  const server = await startFixtureServer()
  t.after(() => server.close())

  const { port } = server.address()
  const result = await renderPage(`http://127.0.0.1:${port}/challenge`, {
    selector: '#content',
  })

  assert.equal(result.contentFound, true)
  assert.equal(result.challenge, false)
  assert.match(result.html, /通過 challenge 後取得的正文/)
})

test('renderPage 會帶上 same-origin Referer，並忽略 cross-origin', async (t) => {
  const server = await startFixtureServer()
  t.after(() => server.close())

  const { port } = server.address()
  const base = `http://127.0.0.1:${port}`
  const url = `${base}/referer-page`

  lastReferer = null
  await renderPage(url, { selector: '#content', referer: `${base}/list` })
  assert.equal(lastReferer, `${base}/list`)

  lastReferer = null
  await renderPage(url, {
    selector: '#content',
    referer: 'https://evil.example/',
  })
  assert.equal(lastReferer, null)
})

test('renderPage 在正文不存在時回報 contentFound=false', async (t) => {
  const server = await startFixtureServer()
  t.after(() => server.close())

  const { port } = server.address()
  const result = await renderPage(`http://127.0.0.1:${port}/empty`, {
    selector: '#content',
  })

  assert.equal(result.contentFound, false)
  assert.equal(result.challenge, false)
})

test('renderPage 併發上限為 4，結束後 Context 歸零', async (t) => {
  const server = await startFixtureServer()
  t.after(() => server.close())

  const { port } = server.address()
  const url = `http://127.0.0.1:${port}/page`

  let maxActive = 0
  const sampler = setInterval(() => {
    maxActive = Math.max(maxActive, getActiveContexts())
  }, 5)

  await Promise.all(
    Array.from({ length: 8 }, () => renderPage(url, { selector: '#content' })),
  )

  clearInterval(sampler)

  assert.ok(maxActive >= 1, `maxActive=${maxActive}`)
  assert.ok(maxActive <= 4, `併發上限應為 4，實際 ${maxActive}`)
  assert.equal(getActiveContexts(), 0)
})
