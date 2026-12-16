// session-store 測試：不啟動瀏覽器，只驗證檔案儲存與 TTL。

import test from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs/promises'
import path from 'node:path'
import os from 'node:os'

// 設定環境變數（必須在 import 模組之前）
const testDir = path.join(os.tmpdir(), `sidecar-session-test-${Date.now()}`)
process.env.SIDECAR_SESSION_DIR = testDir
process.env.SIDECAR_SESSION_TTL_MIN = '1' // 1 分鐘 TTL，測試過期用
process.env.SIDECAR_MAX_SESSION_HOSTS = '3'

// 動態 import 以使用新的環境變數
const {
  getSessionState,
  saveSessionState,
  deleteSessionState,
  getSessionStateSize,
  pruneExpiredSessions,
  getSessionTtlMs,
  getMaxSessionHosts,
} = await import('../src/session-store.js')

test('session-store 基本讀寫', async (t) => {
  const host = 'example.com'
  const state = { cookies: [{ name: 'cf_clearance', value: 'abc123' }], origins: [] }

  // 初始應為 null
  assert.equal(await getSessionState(host), null)

  // 寫入
  await saveSessionState(host, state)

  // 讀取應回傳相同內容
  const loaded = await getSessionState(host)
  assert.deepEqual(loaded, state)

  // 大小應為 1
  assert.equal(await getSessionStateSize(), 1)

  // 清除
  await deleteSessionState(host)
  assert.equal(await getSessionState(host), null)
  assert.equal(await getSessionStateSize(), 0)
})

test('session-store 過期清除', async (t) => {
  const host = 'expired.example.com'
  const state = { cookies: [], origins: [] }

  // 直接寫入檔案並將 savedAt 設為過去
  const dir = process.env.SIDECAR_SESSION_DIR
  await fs.mkdir(dir, { recursive: true })
  const filePath = path.join(dir, 'expired___example___com.json')
  const oldData = { savedAt: Date.now() - 2 * 60 * 60 * 1000, state } // 2 小時前，超過 1 分鐘 TTL
  await fs.writeFile(filePath, JSON.stringify(oldData), 'utf-8')

  // 讀取應回傳 null（過期）
  assert.equal(await getSessionState(host), null)
})

test('session-store 最多 host 數量', async (t) => {
  // 清空
  await deleteSessionState()

  const max = await getMaxSessionHosts()
  assert.equal(max, 3)

  // 寫入超過上限的 host (host0, host1, host2, host3, host4)
  for (let i = 0; i < 5; i++) {
    await saveSessionState(`host${i}.example.com`, { cookies: [], origins: [] })
  }

  // 應該只有 3 個
  assert.equal(await getSessionStateSize(), 3)

  // 最舊的 host0, host1 應該被刪除
  assert.equal(await getSessionState('host0.example.com'), null)
  assert.equal(await getSessionState('host1.example.com'), null)

  // 最新的 host2, host3, host4 應該存在
  assert.equal(await getSessionState('host2.example.com') !== null, true)
  assert.equal(await getSessionState('host3.example.com') !== null, true)
  assert.equal(await getSessionState('host4.example.com') !== null, true)

  await deleteSessionState()
})

test('pruneExpiredSessions 清理過期', async (t) => {
  await deleteSessionState()

  const dir = process.env.SIDECAR_SESSION_DIR
  await fs.mkdir(dir, { recursive: true })
  // 建立一個過期檔案
  await fs.writeFile(
    path.join(dir, 'old___example___com.json'),
    JSON.stringify({ savedAt: Date.now() - 2 * 60 * 60 * 1000, state: { cookies: [], origins: [] } }),
    'utf-8'
  )
  // 建立一個未過期檔案
  await saveSessionState('fresh.example.com', { cookies: [], origins: [] })

  const pruned = await pruneExpiredSessions()
  assert.equal(pruned, 1)
  assert.equal(await getSessionState('old.example.com'), null)
  assert.equal(await getSessionState('fresh.example.com') !== null, true)

  await deleteSessionState()
})

test('getSessionTtlMs 與 getMaxSessionHosts', () => {
  assert.equal(getSessionTtlMs(), 60 * 1000) // 1 分鐘
  assert.equal(getMaxSessionHosts(), 3)
})
