//! 統一日誌格式：`[Sidecar] <level> <message>` / `[Sidecar Error] <url>: <message>`。
//! 刻意不輸出 stack trace，避免內部路徑經 HTTP 或日誌外洩。

export function log(level, message) {
  console.log(`[Sidecar] ${String(level).toUpperCase()} ${message}`)
}

export function logError(url, message) {
  console.error(`[Sidecar Error] ${url}: ${message}`)
}
