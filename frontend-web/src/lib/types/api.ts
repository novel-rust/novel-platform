// 資料模型 — 對齊 novel-platform/frontend/src/api/models.rs 與 novel-web/src/mocks/*.json 的實際結構。

export interface PaginationData {
  page: number;
  totalPages: number;
  total?: number;
}

/** for-you.json 書籍元素（推薦卡用） */
export interface Book {
  id: string;
  title: string;
  cover: string;
  author: string;
  description: string;
  category: string;
}

export interface ForYouResponse {
  books: Book[];
}

/** library.json → { books, totalPages, currentPage }（分頁為平鋪） */
export interface LibraryResponse {
  books: LibraryBook[];
  totalPages: number;
  currentPage: number;
}

export interface LibraryBook {
  id: string;
  title: string;
  cover: string;
  author: string;
  authorUrl: string;
  category: string;
  categoryUrl: string;
  status: string;
  /** mock 中為 "125,000" 之類的字串，原樣保留 */
  wordCount: string;
  description: string;
  latestChapter: string;
  latestChapterUrl: string;
  updatedAt: string;
}

/** strongly-recommended.json / classic-completed.json */
export interface RecommendedGroup {
  featuredBook: FeaturedBook;
  recommendedBooks: RecommendedBook[];
  rankedBooks: MetricRankedBook[];
}

export interface FeaturedBook {
  id: string;
  title: string;
  cover: string;
  author: string;
  description: string;
}

export interface RecommendedBook {
  id: string;
  title: string;
  cover: string;
  author: string;
  description: string;
  category: string;
}

/** rankedBooks / new-books-rank.json 元素（含 metric 字串） */
export interface MetricRankedBook {
  id: string;
  title: string;
  author: string;
  metric: string;
  cover: string;
}

/** new-books.json 元素 */
export interface NewBook {
  id: string;
  cover: string;
  title: string;
  description: string;
  author: string;
  authorUrl: string;
  category: string;
  categoryUrl: string;
}

/** novel-update.json 元素 */
export interface Novel {
  id: string;
  category: string;
  title: string;
  chapter: string;
  wordCount: number;
  author: string;
  updateTime: string;
  isFree: boolean;
  gender: string;
  /** 成人內容佔比（0–100），0 表示無肉 */
  adultRatio: number;
}

/** tags.json 元素（僅 name） */
export interface Category {
  name: string;
}

/** 精選標籤（後端 GET /api/reader/tags?featured=true） */
export interface FeaturedTag {
  id: number;
  name: string;
  groupName: string;
  featured: boolean;
}

/** 已啟用標籤（後端 GET /api/reader/tags，非 featured） */
export interface EnabledTag {
  id: number;
  name: string;
  groupName: string;
  featured: boolean;
}

/** rankings.json 元素 */
export interface RankBook {
  id: string;
  title: string;
  author: string;
  authorUrl: string;
  category: string;
  categoryUrl: string;
  status: string;
  description: string;
  latestChapter: string;
  latestChapterUrl: string;
  updatedAt: string;
  votes: number;
  rank: number;
  cover: string;
}

/** bookshelf.json */
export interface BookshelfResponse {
  books: BookshelfBook[];
  pagination: PaginationData;
}

/** 會員書架項目（後端 GET /api/reader/me/bookshelf 的 BookshelfItemDto） */
export interface BookshelfItem extends BookSummary {
  addedAt: string;
  lastRead: {
    chapterNum: number;
    chapterTitle: string;
    progress: number;
  } | null;
}

export interface BookshelfBook {
  id: string;
  title: string;
  cover: string;
  author: string;
  authorUrl: string;
  category: string;
  categoryUrl: string;
  status: string;
  latestChapter: string;
  latestChapterUrl: string;
  updatedAt: string;
}

/** history.json（含 lastReadTime / readProgress） */
export interface HistoryResponse {
  books: HistoryBook[];
  pagination: PaginationData;
}

export interface HistoryBook {
  id: string;
  title: string;
  cover: string;
  author: string;
  authorUrl: string;
  category: string;
  categoryUrl: string;
  status: string;
  lastReadTime: string;
  readProgress: number;
  latestChapter?: string;
  latestChapterUrl?: string;
  updatedAt?: string;
}

/** messages.json */
export interface MessagesResponse {
  messages: Message[];
  pagination: PaginationData;
}

export interface Message {
  id: string;
  type: string;
  typeLabel: string;
  typeColor: string;
  title: string;
  content: string;
  timestamp: string;
  isRead: boolean;
  /** 群發系統訊息：使用者刪除僅解除自己的關聯 */
  isBroadcast?: boolean;
}

/** bookinfo.json（書籍詳情，扁平結構） */
export interface BookInfo {
  id: string;
  title: string;
  cover: string;
  author: string;
  authorUrl: string;
  isVip: boolean;
  isSigned: boolean;
  serialStatus: string;
  description?: string;
  category: string;
  categoryUrl: string;
  tags: string[];
  /** 標籤 ID（與 tags 同序；後端欄位，mock 無） */
  tagIds?: number[];
  totalClicks: string;
  totalRecommendations: string;
  weeklyRecommendations: string;
  wordCount: string;
  latestChapter: string;
  latestChapterUrl: string;
  updatedAt: string;
  readLink: string;
}

/** chapter-*.json（content 為段落陣列，含 "" 空字串作為視覺間隔） */
export interface ChapterData {
  bookId: string;
  bookTitle: string;
  bookCategory: string;
  categoryTagId?: number | null;
  author: string;
  chapterId: string;
  chapterNum: number;
  chapterTitle: string;
  wordCount: number;
  content: string[];
  /** null 或 "/chapter/1/90894943" 形式路徑字串 */
  prevChapter: string | null;
  nextChapter: string | null;
  updatedAt: string;
}

/** catalogue-1.json */
export interface Catalogue {
  volumes: CatalogueVolume[];
}

export interface CatalogueVolume {
  id: string;
  title: string;
  chapters: CatalogueChapter[];
}

export interface CatalogueChapter {
  id: string;
  title: string;
  isVip: boolean;
  wordCount: number;
  /** 成人內容佔比（0–100，後端欄位，mock 無） */
  adultRatio?: number;
  /** 章節建立日期（後端欄位，mock 無） */
  createdAt?: string;
  /** 章節號（後端欄位，mock 無） */
  chapterNum?: number;
}

/** avatars.json */
export interface Avatar {
  id: string;
  url: string;
}

/** RecommendationForm 提交的表單負載 */
export interface RecommendationPayload {
  title: string;
  author: string;
  description: string;
  source_url?: string;
}

export interface SubmitResult {
  ok: boolean;
  message: string;
}

/** QR code 產生結果（SVG 字串） */
export interface QrCodeResult {
  svg: string;
}

/** 首頁輪播圖項目（後端 GET /api/banners） */
export interface BannerInfo {
  id: number;
  image_url: string;
  title?: string | null;
  link_url?: string | null;
  sort_order: number;
  is_enabled: boolean;
}

/** 讀者端輪播圖（後端 GET /api/reader/banners 的 BannerDto，camelCase） */
export interface ReaderBanner {
  id: number;
  imageUrl: string;
  title: string | null;
  linkUrl: string | null;
  sortOrder: number;
}

/** 書籍摘要（後端 GET /api/reader/home 的 BookSummaryDto，camelCase） */
export interface BookSummary {
  id: string;
  title: string;
  author: string;
  cover: string | null;
  description: string | null;
  category: string | null;
  categoryTagId: number | null;
  tags: string[];
  status: 'ongoing' | 'completed';
  /** 是否為 18+ 內容（封面需遮罩） */
  isAdult: boolean;
  wordCount: number;
  adultRatio: number;
  latestChapter: { num: number; title: string; publicId: number | null } | null;
  updatedAt: string;
  stats: { views: number; favorites: number; recommendations: number };
}

/** 讀者端站點設定 — GET /api/reader/config */
export interface ReaderSiteConfig {
  /** 後台是否啟用內容分級（開啟時每次瀏覽器工作階段都需確認已成年） */
  contentRatingEnabled: boolean;
}

/** 分頁回應（後端 PaginatedDto<T>） */
export interface PaginatedResponse<T> {
  items: T[];
  pagination: {
    page: number;
    pageSize: number;
    total: number;
    totalPages: number;
  };
}

/** 排行榜書籍（BookSummary + rank + metric，metric 為數字） */
export interface RankedBook extends BookSummary {
  rank: number;
  metric: number;
}

/** 多維度排行榜項目（後端 GET /api/reader/stats/rankings，camelCase） */
export interface StatRankedBook {
  rank: number;
  id: string;
  title: string;
  author: string;
  cover: string | null;
  description: string | null;
  status: 'ongoing' | 'completed';
  /** 是否為 18+ 內容（封面需遮罩） */
  isAdult: boolean;
  wordCount: number;
  updatedAt: string;
  metric: number;
}

/** 精選欄位（後端 GET /api/reader/curated/{type} 的 CuratedGroupDto） */
export interface CuratedGroup {
  featured: BookSummary | null;
  recommended: BookSummary[];
  ranked: RankedBook[];
}

/** 書籍詳情（後端 GET /api/reader/books/{id}，BookSummary 攤平 + 額外欄位） */
export interface BookDetail extends BookSummary {
  isVip: boolean;
  isSigned: boolean;
  adultRatio: number;
  readLink: string;
  /** 全部標籤 id（與 tags 同序） */
  tagIds: number[];
}

/** 目錄章節（後端 GET /api/reader/books/{id}/catalogue） */
export interface CatalogueChapterDto {
  num: number;
  title: string;
  wordCount: number;
  adultRatio: number;
  createdAt: string;
  /** chapter public_id，優先用於前端連結；缺省時退回 chapter_num */
  publicId: number | null;
}

export interface CatalogueVolumeDto {
  id: string;
  title: string;
  chapters: CatalogueChapterDto[];
}

export interface CatalogueDto {
  volumes: CatalogueVolumeDto[];
}

/** 章節內容（後端 GET /api/reader/books/{id}/chapters/{num}） */
export interface ChapterContentDto {
  bookId: string;
  bookTitle: string;
  bookCategory: string;
  categoryTagId: number | null;
  author: string;
  chapterNum: number;
  chapterTitle: string;
  wordCount: number;
  content: string[];
  prevChapter: number | null;
  nextChapter: number | null;
  updatedAt: string;
}

/** 首頁聚合資料（後端 GET /api/reader/home 的 HomeDto，camelCase） */
export interface HomeData {
  banners: ReaderBanner[];
  recommendations: BookSummary[];
  strongly: CuratedGroup | null;
  newBooks: BookSummary[];
  newBooksRank: RankedBook[];
  classic: CuratedGroup | null;
  updates: BookSummary[];
}

/** 本地閱讀記錄（localStorage，長期有效，直到清空瀏覽器歷史資料） */
export interface ReadingHistoryRecord {
  /** 書籍 public_id */
  bookId: string;
  /** 書籍標題 */
  bookTitle: string;
  /** 書籍封面 */
  bookCover: string | null;
  /** 書籍是否為 18+ 內容（用於本機閱讀歷史的封面遮罩） */
  isAdult?: boolean;
  /** 當前章節號 */
  chapterNum: number;
  /** 當前章節標題 */
  chapterTitle: string;
  /** 當前章節 public_id（可為 null，尚未閱讀過） */
  chapterPublicId: number | string | null;
  /** 最後閱讀時間（ISO 字串） */
  lastReadTime: string;
  /** 閱讀進度（0–100） */
  readProgress: number;
}
