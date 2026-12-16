import { getBook, getCatalogue, getChapter, recordBookView } from '$lib/api';
import { error } from '@sveltejs/kit';

/**
 * 是否為中文字（CJK 統一表意文字、擴充 A/B、相容表意文字）。
 * 對應 frontend/src/components/detail/chapter_content.rs 的 is_chinese_char。
 * 只有首行首字為中文字時才做首字加粗放大，標點、符號、英數一律不加粗。
 */
function isChineseChar(c: string): boolean {
  const code = c.codePointAt(0);
  if (code === undefined) return false;
  return (
    (code >= 0x3400 && code <= 0x4dbf) ||
    (code >= 0x4e00 && code <= 0x9fff) ||
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0x20000 && code <= 0x2fa1f)
  );
}

export async function load({ params }: { params: { bookId: string; chapterId: string } }) {
  try {
    const chapterData = await getChapter(params.bookId, params.chapterId);

    // 記錄閱讀（後端同一本書 10 分鐘內只記一次，不區分遊客或登入會員）
    void recordBookView(params.bookId);

    if (chapterData.content && Array.isArray(chapterData.content)) {
      (chapterData as { contentHtml?: string }).contentHtml = chapterData.content
        .map((para: string, index: number) => {
          // 僅首段、且首字為中文字時，才把首字包進 .first-letter（放大加粗）
          if (index === 0 && para.length > 0) {
            const chars = Array.from(para);
            const firstChar = chars[0];
            if (isChineseChar(firstChar)) {
              const rest = chars.slice(1).join('');
              return `<p><span class="first-letter">${firstChar}</span>${rest}</p>`;
            }
          }
          return `<p>${para}</p>`;
        })
        .join('');
    }

    // 取得封面與總章節數（容錯，不影響章節閱讀）
    let bookCover: string | null = null;
    let bookIsAdult = false;
    let totalChapters = 0;

    try {
      const bookDetail = await getBook(params.bookId);
      bookCover = bookDetail.cover ?? null;
      bookIsAdult = bookDetail.isAdult ?? false;
    } catch {
      // 封面取得失敗不影響閱讀
    }

    try {
      const catalogue = await getCatalogue(params.bookId);
      totalChapters = catalogue.volumes.reduce((sum, v) => sum + v.chapters.length, 0);
    } catch {
      // 總章節數取得失敗不影響閱讀
    }

    return {
      chapterData,
      bookCover,
      bookIsAdult,
      totalChapters,
    };
  } catch (err) {
    throw error(500, '無法載入章節內容');
  }
}
