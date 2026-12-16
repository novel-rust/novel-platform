//! 資源攔截策略：
//! - 只阻擋媒體（video/audio）與已知追蹤/廣告域名。
//! - 放行 CSS、圖片、字型，讓頁面更像真實瀏覽器，並提高 challenge 通過率。

import { config } from './config.js'

export function isTrackerUrl(rawUrl) {
  try {
    const host = new URL(rawUrl).hostname.toLowerCase()
    return config.trackerHostPatterns.some((pattern) => pattern.test(host))
  } catch {
    return false
  }
}

export function shouldBlockRequest(request) {
  if (config.blockedResourceTypes.includes(request.resourceType())) {
    return true
  }
  return isTrackerUrl(request.url())
}
