//! Sidecar 代理狀態：從後端 API 獲取並同步代理開關與 URL。
//! Sidecar 為獨立 Node.js 進程，管理後台透過後端 API 儲存設定，
//! Sidecar 定期輪詢 `/api/admin/crawl/sidecar/proxy` 取得最新狀態。

export class ProxyState {
  constructor(baseUrl = 'http://127.0.0.1:8080') {
    this.baseUrl = baseUrl.replace(/\/$/, '');
    this.url = null;        // null = 直連
    this.enabled = false;   // 預設禁用
    this.timer = null;
  }

  /** 取得實際可用的代理 URL（啟用且有 URL 時回傳字串，否則 null） */
  effectiveUrl() {
    return this.enabled && this.url ? this.url : null;
  }

  /** 從後端 API 抓取代理設定 */
  async fetch() {
    try {
      const res = await fetch(`${this.baseUrl}/api/admin/crawl/sidecar/proxy`, {
        headers: { Accept: 'application/json' },
      });
      if (!res.ok) return;
      const data = await res.json();
      if (typeof data.enabled === 'boolean') this.enabled = data.enabled;
      if (typeof data.url === 'string') {
        this.url = data.url.trim() || null;
      }
    } catch (err) {
      // 靜默忽略：後端未啟動時不應干擾 Sidecar 運作
    }
  }

  /** 啟動定期輪詢（預設每 30 秒） */
  start(intervalMs = 30_000) {
    this.fetch(); // 立即抓取一次
    if (this.timer) clearInterval(this.timer);
    this.timer = setInterval(() => this.fetch(), intervalMs);
    this.timer.unref();
  }

  stop() {
    if (this.timer) clearInterval(this.timer);
    this.timer = null;
  }
}

export const proxyState = new ProxyState();
