import { writable } from 'svelte/store';
import type { ReadingHistoryRecord } from '$lib/types/api';

const STORAGE_KEY = 'novelReadingHistory';

function createReadingHistoryStore() {
  const initial: ReadingHistoryRecord[] = [];

  const { subscribe, set, update } = writable<ReadingHistoryRecord[]>(initial);

  // 讀取本地儲存（長期有效，直到清空瀏覽器歷史資料）
  if (typeof window !== 'undefined') {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) {
          set(parsed);
        }
      }
    } catch (e) {
      console.error('Failed to read reading history from localStorage', e);
    }
  }

  subscribe((value) => {
    if (typeof window !== 'undefined') {
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(value));
      } catch (e) {
        console.error('Failed to write reading history to localStorage', e);
      }
    }
  });

  /**
   * 新增或更新閱讀記錄。若同一書籍已有記錄，則更新章節與時間；
   * 否則插入新記錄。記錄數量上限 100 筆，舊的移除。
   */
  function addOrUpdate(record: Partial<ReadingHistoryRecord> & { bookId: string }) {
    update((records) => {
      const now = new Date().toISOString();
      const existingIndex = records.findIndex((r) => r.bookId === record.bookId);

      const merged: ReadingHistoryRecord = existingIndex >= 0
        ? { ...records[existingIndex], ...record, lastReadTime: now }
        : {
            bookId: record.bookId,
            bookTitle: record.bookTitle ?? '',
            bookCover: record.bookCover ?? null,
            isAdult: record.isAdult ?? false,
            chapterNum: record.chapterNum ?? 0,
            chapterTitle: record.chapterTitle ?? '',
            chapterPublicId: record.chapterPublicId ?? null,
            lastReadTime: now,
            readProgress: record.readProgress ?? 0,
          };

      const next = existingIndex >= 0
        ? [...records]
        : [merged, ...records];

      if (existingIndex >= 0) {
        next.splice(existingIndex, 1, merged);
      }

      // 依 lastReadTime 降序排序，保留最多 100 筆
      next.sort((a, b) => new Date(b.lastReadTime).getTime() - new Date(a.lastReadTime).getTime());
      return next.slice(0, 100);
    });
  }

  /** 依 bookId 取得該書籍的閱讀記錄 */
  function getByBookId(bookId: string): ReadingHistoryRecord | undefined {
    let found: ReadingHistoryRecord | undefined;
    subscribe((records) => {
      found = records.find((r) => r.bookId === bookId);
    })();
    return found;
  }

  /** 取得全部閱讀記錄（依最後閱讀時間降序） */
  function getAll(): ReadingHistoryRecord[] {
    let all: ReadingHistoryRecord[] = [];
    subscribe((records) => {
      all = [...records];
    })();
    return all;
  }

  /** 只更新指定書籍的部分欄位，不更動 lastReadTime（避免回填時重排歷史） */
  function patch(bookId: string, fields: Partial<ReadingHistoryRecord>) {
    update((records) =>
      records.map((r) => (r.bookId === bookId ? { ...r, ...fields } : r))
    );
  }

  /** 移除指定書籍的閱讀記錄 */
  function remove(bookId: string) {
    update((records) => records.filter((r) => r.bookId !== bookId));
  }

  /** 清除全部閱讀記錄 */
  function clear() {
    update(() => []);
  }

  return {
    subscribe,
    addOrUpdate,
    getByBookId,
    getAll,
    patch,
    remove,
    clear,
  };
}

export const readingHistoryStore = createReadingHistoryStore();
