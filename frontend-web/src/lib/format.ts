/**
 * 統一數字格式化（點擊數／推薦數／收藏數／字數）：
 * ≥1,000,000 → XM、≥1000 → XK、否則原值；小數點後非 0 時顯示至多 2 位（去尾零）。
 */
export function formatCount(n: number): string {
  const fmt = (v: number) => String(parseFloat(v.toFixed(2)));
  if (n >= 1_000_000) return `${fmt(n / 1_000_000)}M`;
  if (n >= 1000) return `${fmt(n / 1000)}K`;
  return String(n);
}

/**
 * 統一日期格式化：ISO(UTC) → 本地時間 → 相對時間。
 * <60 秒 → 剛才；<60 分鐘 → X 分鐘前；<24 小時 → X 小時前；<7 天 → X 天前；否則直接顯示 YYYY-MM-DD。
 */
export function formatRelativeTime(iso: string): string {
  if (!iso) return '';
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;

  const diffMs = Date.now() - date.getTime();
  const minutes = Math.floor(diffMs / 60000);

  if (minutes < 1) return '剛才';
  if (minutes < 60) return `${minutes} 分鐘前`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} 小時前`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days} 天前`;

  const y = date.getFullYear();
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

/**
 * 書籍連載狀態顯示文字。
 * 後端回傳 `ongoing` / `completed`，舊 mock 為中文「連載中」/「已完結」，
 * 一律統一成品牌用語：連載未完 / 終章全本。
 */
export function formatBookStatus(status?: string | null): string {
  switch (status) {
    case 'ongoing':
    case '連載中':
      return '連載未完';
    case 'completed':
    case '已完結':
      return '終章全本';
    default:
      return status ?? '';
  }
}
