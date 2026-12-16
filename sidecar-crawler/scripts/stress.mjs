// Sidecar 壓力測試：併發渲染、延遲分佈與記憶體觀察。
//
// 使用方式：
//   SIDECAR_URL=http://127.0.0.1:3001 \
//   STRESS_URLS=https://example.com,https://example.org \
//   STRESS_CONCURRENCY=10 \
//   npm run stress
//
// 注意：預設 Sidecar MAX_CONCURRENCY=4、MAX_QUEUE=8；
// 超過 12 個併發請求會得到 429，屬預期行為。

const base = (process.env.SIDECAR_URL || 'http://127.0.0.1:3001').replace(
  /\/$/,
  '',
)
const urls = (process.env.STRESS_URLS || 'https://example.com')
  .split(',')
  .map((value) => value.trim())
  .filter(Boolean)
const concurrency = Number.parseInt(
  process.env.STRESS_CONCURRENCY || '10',
  10,
)

async function readHealth() {
  try {
    const res = await fetch(`${base}/health`)
    return await res.json()
  } catch {
    return null
  }
}

async function renderOnce(url) {
  const started = performance.now()
  try {
    const res = await fetch(
      `${base}/render?url=${encodeURIComponent(url)}`,
    )
    const body = await res.text()
    return {
      status: res.status,
      ms: performance.now() - started,
      bytes: body.length,
      error: res.ok ? null : body.slice(0, 200),
    }
  } catch (err) {
    return {
      status: 0,
      ms: performance.now() - started,
      bytes: 0,
      error: err.message,
    }
  }
}

function percentile(sorted, q) {
  if (sorted.length === 0) return 0
  const index = Math.min(
    sorted.length - 1,
    Math.floor(q * sorted.length),
  )
  return sorted[index]
}

const before = await readHealth()
const startedAt = performance.now()

const results = await Promise.all(
  Array.from({ length: concurrency }, (_, index) =>
    renderOnce(urls[index % urls.length]),
  ),
)

const totalMs = performance.now() - startedAt
const after = await readHealth()
const latencies = results.map((r) => r.ms).sort((a, b) => a - b)
const failures = results.filter((r) => r.status !== 200)

const report = {
  base,
  concurrency,
  urls,
  totalMs: Math.round(totalMs),
  ok: results.length - failures.length,
  failed: failures.length,
  statuses: results.reduce((acc, r) => {
    acc[r.status] = (acc[r.status] || 0) + 1
    return acc
  }, {}),
  p50ms: Math.round(percentile(latencies, 0.5)),
  p95ms: Math.round(percentile(latencies, 0.95)),
  maxMs: Math.round(latencies.at(-1) ?? 0),
  rssBeforeMb: before?.memory?.rssMb ?? null,
  rssAfterMb: after?.memory?.rssMb ?? null,
  activeContextsAfter: after?.activeContexts ?? null,
}

console.log(JSON.stringify(report, null, 2))

if (failures.length > 0) {
  console.error(
    `\n${failures.length} 個請求失敗，首筆：${failures[0].status} ${failures[0].error ?? ''}`,
  )
  process.exitCode = 1
}
