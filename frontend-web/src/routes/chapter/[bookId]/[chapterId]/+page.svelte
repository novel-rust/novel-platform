<script lang="ts">
  import { page } from '$app/state';
  import { settingsStore } from '$lib/stores/settingsStore';
  import { readingHistoryStore } from '$lib/stores/readingHistoryStore';
  import { getAuthToken, updateReadingProgress } from '$lib/api';
  import ChapterContent from '$lib/components/ChapterContent.svelte';
  import ChapterNavbar from '$lib/components/ChapterNavbar.svelte';
  import BottomNav from '$lib/components/BottomNav.svelte';
  import CatalogueModal from '$lib/components/CatalogueModal.svelte';
  import FloatingToolbar from '$lib/components/FloatingToolbar.svelte';
  import QRCodeModal from '$lib/components/QRCodeModal.svelte';
  import ReportModal from '$lib/components/ReportModal.svelte';
  import SettingsModal from '$lib/components/SettingsModal.svelte';
  import { SITE_TITLE } from '$lib/constants';

  let { data } = $props();

  const params = $derived(page.params);

  // 章節載入時，自動保存閱讀記錄到本地（localStorage，長期有效）
  $effect(() => {
    if (!data?.chapterData || !params.bookId || !params.chapterId) return;
    const { chapterData } = data;
    const totalChapters = data.totalChapters ?? 0;
    const progress = totalChapters > 0 ? Math.round((chapterData.chapterNum / totalChapters) * 100) : 0;
    readingHistoryStore.addOrUpdate({
      bookId: params.bookId,
      bookTitle: chapterData.bookTitle,
      bookCover: data.bookCover ?? null,
      isAdult: data.bookIsAdult ?? false,
      chapterNum: chapterData.chapterNum,
      chapterTitle: chapterData.chapterTitle,
      chapterPublicId: params.chapterId, // 僅使用 chapter public_id，禁止使用 chapter.num
      readProgress: progress,
    });

    // 登入會員：同步閱讀進度到後端記憶體緩衝（批量落盤）；遊客僅保留本地記錄。
    if (getAuthToken()) {
      void updateReadingProgress(params.bookId, chapterData.chapterNum, progress);
    }
  });

  // 設定變更 → 更新 :root 的 --reader-* CSS 變數（章節頁樣式統一以 var(--reader-*) 取值）。
  // 首屏由 app.html 的 PREPAINT_SCRIPT 先行套用，這裡只負責「使用者改設定後」的即時更新。
  $effect(() => {
    const unsubscribe = settingsStore.subscribe((s) => {
      if (typeof document === 'undefined') return;
      const root = document.documentElement.style;
      root.setProperty('--reader-font-family', s.fontFamily);
      root.setProperty('--reader-font-size', `${s.fontSize}px`);
      root.setProperty('--reader-bg-body', s.colorScheme.body);
      root.setProperty('--reader-bg-main', s.colorScheme.main);
      root.setProperty('--reader-text', s.colorScheme.text);
      root.setProperty('--reader-page-width', s.pageWidth);
    });
    return unsubscribe;
  });
</script>

<svelte:head>
  <title>{data.chapterData.chapterTitle} - {data.chapterData.bookTitle} - {SITE_TITLE}</title>
</svelte:head>

<div
  id="main-container"
  class="mx-auto"
  style="width: var(--reader-page-width); max-width: var(--reader-page-width); transition: width 0.3s, max-width 0.3s;"
>
  <ChapterNavbar />
  <!-- 閱讀進度條：固定於頁面頂端，隨章節內容滾動變化（CSS Scroll-driven） -->
  <div class="progress-track" />
  <div class="progress-fill" />
  <main class="pb-8">
    <ChapterContent chapterData={data.chapterData} />
    <BottomNav bookId={params.bookId} chapterData={data.chapterData} />
  </main>
</div>

<FloatingToolbar bookId={params.bookId} />
<CatalogueModal currentChapterId={params.chapterId} />
<SettingsModal />
<QRCodeModal />
<ReportModal />

<style>
  /* 閱讀進度條軌道：固定於頁面最上方，橫跨瀏覽器全寬 */
  .progress-track {
    position: fixed;
    top: 0;
    left: 0;
    width: 100%;
    height: 3px;
    background: rgba(0, 0, 0, 0.08);
    z-index: 40;
  }

  /* 閱讀進度條填充：黑色，隨章節內容滾動比例擴大（CSS Scroll-driven，合成執行緒處理） */
  .progress-fill {
    position: fixed;
    top: 0;
    left: 0;
    width: 100%;
    height: 3px;
    background: #000000;
    transform: scaleX(0);
    transform-origin: left;
    z-index: 45;
    animation: progressFill linear both;
    animation-timeline: scroll();
  }

  @keyframes progressFill {
    from {
      transform: scaleX(0);
    }
    to {
      transform: scaleX(1);
    }
  }
</style>
