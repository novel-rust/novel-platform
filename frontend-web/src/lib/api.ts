// API 資料存取層 — 對齊 novel-web/src/lib/api.ts。
// 開發階段以 mock JSON 回退；`PUBLIC_API_BASE` 設定後改打真實後端。

import forYouData from '../mocks/for-you.json';
import stronglyRecommendedData from '../mocks/strongly-recommended.json';
import classicCompletedData from '../mocks/classic-completed.json';
import newBooksData from '../mocks/new-books.json';
import newBooksRankData from '../mocks/new-books-rank.json';
import novelUpdateData from '../mocks/novel-update.json';
import categoriesData from '../mocks/tags.json';
import libraryData from '../mocks/library.json';
import rankingsData from '../mocks/rankings.json';
import bookshelfData from '../mocks/bookshelf.json';
import historyData from '../mocks/history.json';
import messagesData from '../mocks/messages.json';
import bookinfoData from '../mocks/bookinfo.json';
import chapterData from '../mocks/chapter-1-90894942.json';
import catalogueData from '../mocks/catalogue-1.json';
import avatarsData from '../mocks/avatars.json';

const MOCK_DATA: Record<string, unknown> = {
  '/for-you': forYouData,
  '/strongly-recommended': stronglyRecommendedData,
  '/classic-completed': classicCompletedData,
  '/new-books': newBooksData,
  '/new-books-rank': newBooksRankData,
  '/novel-update': novelUpdateData,
  '/categories': categoriesData,
  '/library': libraryData,
  '/rankings': rankingsData,
  '/bookshelf': bookshelfData,
  '/history': historyData,
  '/messages': messagesData,
  '/bookinfo': bookinfoData,
  '/chapter/1/90894942': chapterData,
  '/catalogue/1': catalogueData,
  '/avatars': avatarsData,
};

export function getMockData(endpoint: string): unknown {
  const cleanEndpoint = endpoint.split('?')[0];
  if (MOCK_DATA[cleanEndpoint]) {
    return MOCK_DATA[cleanEndpoint];
  }
  if (cleanEndpoint.startsWith('/chapter/')) {
    return chapterData;
  }
  if (cleanEndpoint.startsWith('/catalogue/')) {
    return catalogueData;
  }
  if (cleanEndpoint.startsWith('/bookinfo/')) {
    return bookinfoData;
  }
  return null;
}

export const API_ENDPOINTS = {
  FOR_YOU: '/for-you',
  STRONGLY_RECOMMENDED: '/strongly-recommended',
  CLASSIC_COMPLETED: '/classic-completed',
  NEW_BOOKS: '/new-books',
  NEW_BOOKS_RANK: '/new-books-rank',
  NOVEL_UPDATE: '/novel-update',
  CATEGORIES: '/categories',
  LIBRARY: '/library',
  RANKINGS: '/rankings',
  BOOKSHELF: '/bookshelf',
  HISTORY: '/history',
  MESSAGES: '/messages',
  BOOKINFO: '/bookinfo',
} as const;

const API_BASE_URL = import.meta.env?.PUBLIC_API_BASE || '';

export function getApiUrl(path: string): string {
  return API_BASE_URL + (path.startsWith('/') ? path : '/' + path);
}

export async function apiClient(endpoint: string, options?: RequestInit): Promise<Response> {
  const mockData = getMockData(endpoint);
  if (mockData) {
    return new Response(JSON.stringify(mockData), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    });
  }

  const url = getApiUrl(endpoint);
  const token = getAuthToken();
  return fetch(url, {
    ...options,
    headers: {
      'Content-Type': 'application/json',
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
      ...options?.headers,
    },
  });
}

/** 取得目前登入會員資訊 — GET /api/auth/member/me */
export async function getAuthMember() {
  const response = await apiClient('/api/auth/member/me');
  if (!response.ok) {
    throw new Error('取得會員資訊失敗');
  }
  return response.json();
}

export const client = {
  get: (endpoint: string) => apiClient(endpoint),
};

export const key = {};

/** 前端會員登入 — POST /api/auth/member/login */
export async function memberLogin(username: string, password: string) {
  const response = await apiClient('/api/auth/member/login', {
    method: 'POST',
    body: JSON.stringify({ username, password }),
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '登入失敗' }));
    throw new Error(err.message ?? '登入失敗');
  }
  return response.json();
}

/** 前端會員註冊 — POST /api/auth/member/register */
export async function memberRegister(username: string, email: string | null, password: string) {
  const response = await apiClient('/api/auth/member/register', {
    method: 'POST',
    body: JSON.stringify({ username, password, email: email || undefined }),
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '註冊失敗' }));
    throw new Error(err.message ?? '註冊失敗');
  }
  return response.json();
}

/** 前端會員找回密碼 — POST /api/auth/member/forgot-password */
export async function memberForgotPassword(email: string) {
  const response = await apiClient('/api/auth/member/forgot-password', {
    method: 'POST',
    body: JSON.stringify({ email }),
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '發送失敗' }));
    throw new Error(err.message ?? '發送失敗');
  }
  return response.json();
}

/** 前端會員修改密碼 — PUT /api/auth/member/password */
export async function memberChangePassword(oldPassword: string, newPassword: string) {
  const response = await apiClient('/api/auth/member/password', {
    method: 'PUT',
    body: JSON.stringify({ old_password: oldPassword, new_password: newPassword }),
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '密碼修改失敗' }));
    throw new Error(err.message ?? '密碼修改失敗');
  }
  return response.json();
}

/** 前端會員上傳頭像 URL — POST /api/auth/member/avatar */
export async function memberUploadAvatarUrl(avatarUrl: string | null) {
  const response = await apiClient('/api/auth/member/avatar', {
    method: 'POST',
    body: JSON.stringify({ avatar_url: avatarUrl }),
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '頭像上傳失敗' }));
    throw new Error(err.message ?? '頭像上傳失敗');
  }
  return response.json();
}

/** 前端會員修改基本資料 — PUT /api/auth/member/profile */export async function memberUpdateProfile(nickname: string, email: string | null) {
  const response = await apiClient('/api/auth/member/profile', {
    method: 'PUT',
    body: JSON.stringify({ nickname, email: email || undefined }),
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '基本資料修改失敗' }));
    throw new Error(err.message ?? '基本資料修改失敗');
  }
  return response.json();
}

/** 前端會員更新「全部顯示 18+ 封面」偏好 — PATCH /api/auth/member/preferences */
export async function memberUpdateAdultCoverPreference(showAdultCovers: boolean) {
  const response = await apiClient('/api/auth/member/preferences', {
    method: 'PATCH',
    body: JSON.stringify({ show_adult_covers: showAdultCovers }),
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '偏好設定儲存失敗' }));
    throw new Error(err.message ?? '偏好設定儲存失敗');
  }
  return response.json();
}

/** 前端會員上傳頭像文件 — POST /api/auth/member/avatar (multipart/form-data) */
export async function memberUploadAvatarFile(file: File) {
  const formData = new FormData();
  formData.append('avatarFile', file);
  const token = getAuthToken();
  const url = getApiUrl('/api/auth/member/avatar');
  const response = await fetch(url, {
    method: 'POST',
    headers: {
      ...(token ? { Authorization: `Bearer ${token}` } : {}),
    },
    body: formData,
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '頭像上傳失敗' }));
    throw new Error(err.message ?? '頭像上傳失敗');
  }
  return response.json();
}

/** 儲存 JWT token 到本地（供後續帶入 Authorization 標頭） */
export function saveAuthToken(token: string) {
  if (typeof localStorage !== 'undefined') {
    localStorage.setItem('auth_token', token);
  }
}

/** 讀取本地 JWT token */
export function getAuthToken(): string | null {
  if (typeof localStorage !== 'undefined') {
    return localStorage.getItem('auth_token');
  }
  return null;
}

/** 移除本地 JWT token（登出） */
export function removeAuthToken() {
  if (typeof localStorage !== 'undefined') {
    localStorage.removeItem('auth_token');
  }
}

/** 帶 HTTP 狀態碼的錯誤，供 load 依 status 判斷（如 404 → 跳轉 404 頁） */
export class HttpError extends Error {
  status: number;
  constructor(status: number) {
    super(`HTTP error! status: ${status}`);
    this.status = status;
  }
}

/** 精選標籤（書庫二級菜單）— 對齊 frontend-reader getFeaturedTags() */
export async function getFeaturedTags(): Promise<import('./types/api').FeaturedTag[]> {
  const response = await apiClient('/api/reader/tags?featured=true');
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 已啟用標籤（書庫「展示更多」彈窗，含 groupName 分組）— 對齊 frontend-reader getEnabledTags() */
export async function getEnabledTags(): Promise<import('./types/api').EnabledTag[]> {
  const response = await apiClient('/api/reader/tags');
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 首頁聚合資料（新書精選等）— 對齊 frontend-reader getHome() */
export async function getHome(): Promise<import('./types/api').HomeData> {
  const response = await apiClient('/api/reader/home');
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 首頁輪播圖 — 對齊 frontend-reader getBanners() */
export async function getBanners(): Promise<import('./types/api').ReaderBanner[]> {
  const response = await apiClient('/api/reader/banners');
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 讀者端站點設定（內容分級開關）— GET /api/reader/config */
export async function getReaderSiteConfig(): Promise<import('./types/api').ReaderSiteConfig> {
  const response = await apiClient('/api/reader/config');
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 精選榜單（強力推薦/新書/經典完結）— 對齊 frontend-reader getCurated() */
export async function getCurated(
  listType: 'strongly' | 'new' | 'classic'
): Promise<import('./types/api').CuratedGroup> {
  const response = await apiClient(`/api/reader/curated/${listType}`);
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 推薦好書投稿 — POST /api/reader/recommendations（需登入） */
export async function submitRecommendation(input: {
  title: string;
  author: string;
  description?: string;
  sourceUrl?: string;
}): Promise<void> {
  const response = await apiClient('/api/reader/recommendations', {
    method: 'POST',
    body: JSON.stringify(input),
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '提交推薦失敗' }));
    throw new Error(err.message ?? '提交推薦失敗');
  }
}

/** 章節錯誤回報 — POST /api/reader/error-reports */
export async function submitErrorReport(input: {
  bookId: string | number;
  chapterId?: string | number;
  reason: string;
}): Promise<void> {
  const bookId = Number(input.bookId);
  if (!Number.isFinite(bookId)) {
    throw new Error('無效的書籍識別碼');
  }
  const chapterId =
    input.chapterId != null && input.chapterId !== '' ? Number(input.chapterId) : undefined;
  if (chapterId != null && !Number.isFinite(chapterId)) {
    throw new Error('無效的章節識別碼');
  }
  const response = await apiClient('/api/reader/error-reports', {
    method: 'POST',
    body: JSON.stringify({
      bookId,
      chapterId,
      reason: input.reason,
    }),
  });
  if (!response.ok) {
    const err = await response.json().catch(() => ({ message: '回報失敗' }));
    throw new Error(err.message ?? '回報失敗');
  }
}

/** 前台會員訊息列表 — GET /api/reader/me/messages */
export async function getMemberMessages(page = 1, pageSize = 20) {
  const params = new URLSearchParams({
    page: String(page),
    pageSize: String(pageSize),
  });
  const response = await apiClient(`/api/reader/me/messages?${params.toString()}`);
  if (!response.ok) throw new HttpError(response.status);
  return response.json();
}

/** 標記訊息已讀 — PATCH /api/reader/me/messages/{id} */
export async function markMemberMessageRead(messageId: string | number): Promise<void> {
  const response = await apiClient(
    `/api/reader/me/messages/${encodeURIComponent(String(messageId))}`,
    { method: 'PATCH', body: JSON.stringify({ isRead: true }) }
  );
  if (!response.ok) throw new HttpError(response.status);
}

/** 刪除訊息（群發僅解除自己的關聯）— DELETE /api/reader/me/messages/{id} */
export async function deleteMemberMessage(messageId: string | number): Promise<void> {
  const response = await apiClient(
    `/api/reader/me/messages/${encodeURIComponent(String(messageId))}`,
    { method: 'DELETE' }
  );
  if (!response.ok) throw new HttpError(response.status);
}

/** 導航欄搜尋推薦詞（每日 Top 10，前端當天快取） */
export async function getSearchSuggestions(): Promise<string[]> {
  const response = await apiClient('/api/reader/search/suggestions');
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  const body = await response.json();
  return Array.isArray(body.items) ? (body.items as string[]) : [];
}

/** 批次查詢書籍 18+ 旗標（供本機閱讀歷史回填） */
export interface BookAdultFlag {
  id: string;
  publicId: string | null;
  isAdult: boolean;
}

export async function getBookAdultFlags(ids: (string | number)[]): Promise<BookAdultFlag[]> {
  const unique = [...new Set(ids.map(String))].filter(Boolean).slice(0, 100);
  if (unique.length === 0) return [];
  const response = await apiClient(
    `/api/reader/book-meta?ids=${encodeURIComponent(unique.join(','))}`
  );
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  return response.json();
}

/** 讀者端書庫列表（支援多標籤 OR、狀態、排序、分頁） */
export async function getReaderBooks(
  params: {
    page?: number;
    pageSize?: number;
    sort?: 'hot' | 'word_count' | 'latest' | 'collections';
    status?: string;
    tagIds?: (string | number)[];
    /** 只列出後台標記為「經典」的書籍（經典精選） */
    classic?: boolean;
  } = {}
): Promise<import('./types/api').PaginatedResponse<import('./types/api').BookSummary>> {
  const q = new URLSearchParams();
  q.set('page', String(params.page ?? 1));
  q.set('pageSize', String(params.pageSize ?? 50));
  if (params.sort) q.set('sort', params.sort);
  if (params.status && params.status !== 'all') q.set('status', params.status);
  if (params.classic) q.set('classic', '1');
  if (params.tagIds && params.tagIds.length > 0) {
    q.set('tag', params.tagIds.map(String).join(','));
  }
  const response = await apiClient(`/api/reader/books?${q.toString()}`);
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  return response.json();
}

/** 書籍詳情 — 對齊 frontend-reader getBook() */
export async function getBook(bookId: string): Promise<import('./types/api').BookDetail> {
  const response = await apiClient(`/api/reader/books/${encodeURIComponent(bookId)}`);
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  return response.json();
}

/** 書籍目錄 — 對齊 frontend-reader getCatalogue() */
export async function getCatalogue(bookId: string): Promise<import('./types/api').CatalogueDto> {
  const response = await apiClient(`/api/reader/books/${encodeURIComponent(bookId)}/catalogue`);
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 「猜你喜歡」— 登入會員依閱讀／書架個人化；遊客與冷啟動降級為全站熱榜 */
export async function getForYou(limit = 14): Promise<import('./types/api').BookSummary[]> {
  const response = await apiClient(`/api/reader/for-you?limit=${limit}`);
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 相關推薦（書籍詳情右側「同類推薦」）— 對齊 frontend-reader getRelated() */
export async function getRelated(bookId: string): Promise<import('./types/api').BookSummary[]> {
  const response = await apiClient(`/api/reader/books/${encodeURIComponent(bookId)}/related`);
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 章節內容 — 對齊 frontend-reader getChapter() */
export async function getChapter(
  bookId: string,
  chapterId: string
): Promise<import('./types/api').ChapterContentDto> {
  const response = await apiClient(
    `/api/reader/books/${encodeURIComponent(bookId)}/chapters/${encodeURIComponent(chapterId)}`
  );
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 最近更新／完結列表（後端 GET /api/reader/updates，Moka 快取 1 小時） */
export async function getUpdates(
  tagId?: number | null,
  status: 'all' | 'completed' = 'all'
): Promise<import('./types/api').PaginatedResponse<import('./types/api').BookSummary>> {
  const params = new URLSearchParams();
  if (tagId != null) params.set('tag_id', String(tagId));
  if (status !== 'all') params.set('status', status);
  const qs = params.toString();
  const response = await apiClient(`/api/reader/updates${qs ? `?${qs}` : ''}`);
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 多維度排行榜 — 後端 GET /api/reader/stats/rankings（真實 book_stats 資料） */
export async function getStatsRankings(
  params: {
    metric?: 'views' | 'favs' | 'votes';
    period?: 'day' | 'week' | 'month' | 'total';
    status?: 'ongoing' | 'completed';
    newWithinDays?: number;
    limit?: number;
  } = {}
): Promise<import('./types/api').StatRankedBook[]> {
  const q = new URLSearchParams();
  if (params.metric) q.set('metric', params.metric);
  if (params.period) q.set('period', params.period);
  if (params.status) q.set('status', params.status);
  if (params.newWithinDays) q.set('newWithinDays', String(params.newWithinDays));
  if (params.limit) q.set('limit', String(params.limit));
  const qs = q.toString();
  const response = await apiClient(`/api/reader/stats/rankings${qs ? `?${qs}` : ''}`);
  if (!response.ok) {
    throw new Error(`HTTP error! status: ${response.status}`);
  }
  return response.json();
}

/** 收入私藏 — 後端 POST /api/reader/me/bookshelf/{bookId} */
export async function addToBookshelf(bookId: string): Promise<{ inserted: boolean }> {
  const response = await apiClient(
    `/api/reader/me/bookshelf/${encodeURIComponent(bookId)}`,
    { method: 'POST' }
  );
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  return response.json();
}

/** 取消私藏 — 後端 DELETE /api/reader/me/bookshelf/{bookId} */
export async function removeFromBookshelf(bookId: string): Promise<{ removed: boolean }> {
  const response = await apiClient(
    `/api/reader/me/bookshelf/${encodeURIComponent(bookId)}`,
    { method: 'DELETE' }
  );
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  return response.json();
}

/** 是否已收入私藏 — 後端 GET /api/reader/books/{bookId}/shelf-status */
export async function getShelfStatus(bookId: string): Promise<{ inShelf: boolean }> {
  const response = await apiClient(
    `/api/reader/books/${encodeURIComponent(bookId)}/shelf-status`
  );
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  return response.json();
}

/** 記錄一次書籍點擊 — 後端 POST /api/books/{bookId}/view（後端 10 分鐘內同書同 client 去重） */
export async function recordBookView(bookId: string): Promise<void> {
  try {
    await apiClient(`/api/books/${encodeURIComponent(bookId)}/view`, { method: 'POST' });
  } catch {
    // 點擊統計失敗不影響閱讀體驗
  }
}

/** 同步會員閱讀進度 — 後端 PUT /api/reader/me/history/{bookId}（先入記憶體，背景批量落盤） */
export async function updateReadingProgress(
  bookId: string,
  chapterNum: number,
  progress: number
): Promise<void> {
  try {
    await apiClient(`/api/reader/me/history/${encodeURIComponent(bookId)}`, {
      method: 'PUT',
      body: JSON.stringify({ chapterNum, progress }),
    });
  } catch {
    // 進度同步失敗不影響閱讀
  }
}

/** 會員書架列表 — 後端 GET /api/reader/me/bookshelf（需登入，預設每頁 50 條） */
export async function getBookshelf(
  page = 1,
  pageSize = 50
): Promise<
  import('./types/api').PaginatedResponse<import('./types/api').BookshelfItem>
> {
  const params = new URLSearchParams({
    page: String(page),
    pageSize: String(pageSize),
  });
  const response = await apiClient(`/api/reader/me/bookshelf?${params.toString()}`);
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  return response.json();
}

/** 留下心動（推薦）— 後端 POST /api/reader/books/{bookId}/vote（登入會員每書每天限一次） */
export async function voteBook(
  bookId: string
): Promise<{ ok: boolean; already: boolean; recommendCount?: number | null }> {
  const response = await apiClient(
    `/api/reader/books/${encodeURIComponent(bookId)}/vote`,
    { method: 'POST' }
  );
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  return response.json();
}

/** 今日是否已對本書留下心動 — 後端 GET /api/reader/books/{bookId}/vote-status */
export async function getVoteStatus(bookId: string): Promise<{ votedToday: boolean }> {
  const response = await apiClient(
    `/api/reader/books/${encodeURIComponent(bookId)}/vote-status`
  );
  if (!response.ok) {
    throw new HttpError(response.status);
  }
  return response.json();
}
