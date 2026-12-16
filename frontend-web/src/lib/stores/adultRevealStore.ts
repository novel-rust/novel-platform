import { writable, type Writable } from 'svelte/store';

/**
 * 前台 18+ 封面揭示狀態（以書籍 public_id 為 key）。
 *
 * - revealed：讀者主動點開過的書（跨頁、重新整理仍記住）
 * - forceMasked：即使會員開啟「全部顯示」，仍被讀者逐本重新遮罩的書
 */
const REVEALED_KEY = 'adultCoverRevealed';
const FORCE_MASKED_KEY = 'adultCoverForceMasked';
const GLOBAL_ENABLED_KEY = 'adultCoverAllVisible';

function loadSet(key: string): Set<string> {
  if (typeof window === 'undefined') return new Set();
  try {
    const raw = localStorage.getItem(key);
    if (!raw) return new Set();
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return new Set();
    return new Set(parsed.map(String));
  } catch {
    return new Set();
  }
}

function persist(store: Writable<Set<string>>, key: string) {
  if (typeof window === 'undefined') return;
  store.subscribe((ids) => {
    try {
      localStorage.setItem(key, JSON.stringify([...ids]));
    } catch {
      // localStorage 不可用（無痕模式等）時僅維持記憶體狀態
    }
  });
}

export const revealedAdultBooks = writable<Set<string>>(loadSet(REVEALED_KEY));
export const forceMaskedAdultBooks = writable<Set<string>>(loadSet(FORCE_MASKED_KEY));

/**
 * 會員「全部顯示 18+ 封面」的本地快取。
 *
 * 必須同步初始化：若等 authStore 向後端取得會員資料後才放行，
 * 重新整理時會先渲染遮罩再解除，造成一閃而過。
 * 僅在本地仍有登入 token 時才信任快取，登出/無 token 一律從遮罩開始。
 */
function loadGlobalEnabled(): boolean {
  if (typeof window === 'undefined') return false;
  try {
    if (!localStorage.getItem('auth_token')) return false;
    return localStorage.getItem(GLOBAL_ENABLED_KEY) === '1';
  } catch {
    return false;
  }
}

export const globalAdultCoversEnabled = writable<boolean>(loadGlobalEnabled());

if (typeof window !== 'undefined') {
  globalAdultCoversEnabled.subscribe((enabled) => {
    try {
      localStorage.setItem(GLOBAL_ENABLED_KEY, enabled ? '1' : '0');
    } catch {
      // localStorage 不可用時僅維持記憶體狀態
    }
  });
}

persist(revealedAdultBooks, REVEALED_KEY);
persist(forceMaskedAdultBooks, FORCE_MASKED_KEY);

/** 同步會員的「全部顯示」偏好（由 authStore 及用戶中心呼叫）。 */
export function setGlobalAdultCoversEnabled(enabled: boolean): void {
  globalAdultCoversEnabled.set(enabled);
}

/** 標記單本書封面已由讀者手動揭示（同時解除該書的重新遮罩）。 */
export function revealAdultCover(bookId: string): void {
  revealedAdultBooks.update((ids) => {
    if (ids.has(bookId)) return ids;
    const next = new Set(ids);
    next.add(bookId);
    return next;
  });
  forceMaskedAdultBooks.update((ids) => {
    if (!ids.has(bookId)) return ids;
    const next = new Set(ids);
    next.delete(bookId);
    return next;
  });
}

/**
 * 重新遮罩單本書封面。
 * 會員若開了「全部顯示」，此標記仍優先，該書會保持遮罩直到再次點開。
 */
export function maskAdultCover(bookId: string): void {
  revealedAdultBooks.update((ids) => {
    if (!ids.has(bookId)) return ids;
    const next = new Set(ids);
    next.delete(bookId);
    return next;
  });
  forceMaskedAdultBooks.update((ids) => {
    if (ids.has(bookId)) return ids;
    const next = new Set(ids);
    next.add(bookId);
    return next;
  });
}

/** 清除全部「已揭示」紀錄（登出或除錯用）。 */
export function clearRevealedAdultCovers(): void {
  revealedAdultBooks.set(new Set());
}

/** 清除逐本重新遮罩的覆寫（會員開啟「全部顯示」時呼叫，確保全部放行）。 */
export function clearForceMaskedAdultCovers(): void {
  forceMaskedAdultBooks.set(new Set());
}
