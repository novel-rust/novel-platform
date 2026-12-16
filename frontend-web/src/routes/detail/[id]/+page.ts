import type { PageLoad } from './$types';
import { error } from '@sveltejs/kit';
import { getBook, getCatalogue, HttpError, recordBookView } from '$lib/api';

export const load: PageLoad = async ({ params }) => {
  let book = null;
  let catalogue = null;

  try {
    book = await getBook(params.id);
    // 記錄一次書籍點擊（後端同一本書 10 分鐘內去重，適用所有訪客與會員）
    void recordBookView(params.id);
  } catch (e) {
    // 書籍不存在（404）→ 跳轉 404 頁
    if (e instanceof HttpError && e.status === 404) {
      throw error(404, '書籍不存在');
    }
    console.error('Failed to fetch book:', e);
  }
  try {
    catalogue = await getCatalogue(params.id);
  } catch (e) {
    console.error('Failed to fetch catalogue:', e);
  }

  return {
    book,
    catalogue,
    bookId: params.id,
  };
};
