//! Sidecar Session Store：持久化 Playwright storageState。
//!
//! 每個請求仍是獨立 Context，但會選擇性重用指定 host 的 storageState
//!（cookies + localStorage），避免每次都被要求重新驗證。
//! 資料落地於 `data/sessions/<host>.json`，有 TTL 與 host 數量上限，
//! 不會無限成長。

import fs from 'node:fs/promises'
import path from 'node:path'
import os from 'node:os'

const SESSION_TTL_MS =
  Number.parseInt(process.env.SIDECAR_SESSION_TTL_MIN || '1440', 10) * 60 * 1000
const MAX_HOSTS = Number.parseInt(process.env.SIDECAR_MAX_SESSION_HOSTS || '200', 10)

let sessionsDir = null

function getSessionsDir() {
  if (sessionsDir) return sessionsDir
  const dir =
    process.env.SIDECAR_SESSION_DIR ||
    path.join(os.homedir(), '.novel-sidecar', 'sessions')
  sessionsDir = dir
  return dir
}

/** 將 host 轉為安全的檔名（去除特殊字符） */
function hostToFilename(host) {
  return host.replace(/[^a-zA-Z0-9._-]/g, '_')
}

function filenameToHost(filename) {
  return filename.replace(/\.json$/, '')
}

async function ensureDir() {
  const dir = getSessionsDir()
  await fs.mkdir(dir, { recursive: true })
}

async function readSessionFile(host) {
  const dir = getSessionsDir()
  const filePath = path.join(dir, `${hostToFilename(host)}.json`)
  try {
    const content = await fs.readFile(filePath, 'utf-8')
    return JSON.parse(content)
  } catch {
    return null
  }
}

async function writeSessionFile(host, data) {
  await ensureDir()
  const dir = getSessionsDir()
  const filePath = path.join(dir, `${hostToFilename(host)}.json`)
  await fs.writeFile(filePath, JSON.stringify(data), 'utf-8')
}

async function deleteSessionFile(host) {
  const dir = getSessionsDir()
  const filePath = path.join(dir, `${hostToFilename(host)}.json`)
  try {
    await fs.unlink(filePath)
  } catch {
    // 檔案不存在，忽略
  }
}

/** 取得指定 host 的 storageState（過期則刪除並回傳 null） */
export async function getSessionState(host) {
  if (!host) return null

  const data = await readSessionFile(host)
  if (!data) return null

  if (Date.now() - data.savedAt > SESSION_TTL_MS) {
    await deleteSessionFile(host)
    return null
  }

  return data.state
}

/** 儲存指定 host 的 storageState */
export async function saveSessionState(host, state) {
  if (!host || !state) return

  // 若超過 host 上限，刪除最舊的
  const existingFiles = await listSessionFiles()
  if (existingFiles.length >= MAX_HOSTS) {
    // 找出最舊的 savedAt
    let oldestHost = null
    let oldestTime = Infinity
    for (const h of existingFiles) {
      const data = await readSessionFile(h)
      if (data && data.savedAt < oldestTime) {
        oldestTime = data.savedAt
        oldestHost = h
      }
    }
    if (oldestHost) {
      await deleteSessionFile(oldestHost)
    }
  }

  await writeSessionFile(host, { savedAt: Date.now(), state })
}

/** 刪除指定 host 的 session（不指定則刪除全部） */
export async function deleteSessionState(host) {
  if (host) {
    await deleteSessionFile(host)
    return
  }

  const dir = getSessionsDir()
  try {
    await fs.rm(dir, { recursive: true, force: true })
  } catch {
    // 忽略錯誤
  }
}

/** 取得目前儲存的 host 數量 */
export async function getSessionStateSize() {
  return (await listSessionFiles()).length
}

/** 列出所有 session host */
async function listSessionFiles() {
  const dir = getSessionsDir()
  try {
    const files = await fs.readdir(dir)
    return files
      .filter((f) => f.endsWith('.json'))
      .map(filenameToHost)
  } catch {
    return []
  }
}

/** 清理過期的 session（可由定時任務呼叫） */
export async function pruneExpiredSessions() {
  const hosts = await listSessionFiles()
  let pruned = 0
  for (const host of hosts) {
    const data = await readSessionFile(host)
    if (!data) {
      await deleteSessionFile(host)
      pruned += 1
      continue
    }
    if (Date.now() - data.savedAt > SESSION_TTL_MS) {
      await deleteSessionFile(host)
      pruned += 1
    }
  }
  return pruned
}

/** 取得 TTL（毫秒），供外部參考 */
export function getSessionTtlMs() {
  return SESSION_TTL_MS
}

/** 取得最大 host 數量 */
export function getMaxSessionHosts() {
  return MAX_HOSTS
}
