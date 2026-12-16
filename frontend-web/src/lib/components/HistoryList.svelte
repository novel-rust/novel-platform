<script lang="ts">
  import { onMount } from 'svelte';
  import BookshelfSkeleton from './BookshelfSkeleton.svelte';
  import { readingHistoryStore } from '$lib/stores/readingHistoryStore';
  import { getBookAdultFlags } from '$lib/api';
  import { formatRelativeTime } from '$lib/format';
  import type { ReadingHistoryRecord } from '$lib/types/api';
  import Pagination from '$lib/components/Pagination.svelte';
  import AdultCover from '$lib/components/AdultCover.svelte';

  let books = $state<ReadingHistoryRecord[]>([]);
  let pagination = $state<{ page: number; totalPages: number; total: number } | null>(null);
  let isLoading = $state(true);
  let currentPage = $state(1);
  const PAGE_SIZE = 50;

  function loadPage(page: number) {
    isLoading = true;
    try {
      const all = readingHistoryStore.getAll();
      const total = all.length;
      const totalPages = Math.ceil(total / PAGE_SIZE) || 1;
      const start = (page - 1) * PAGE_SIZE;
      books = all.slice(start, start + PAGE_SIZE);
      pagination = { page, totalPages, total };
      currentPage = page;
    } catch (error) {
      console.error('Failed to load reading history:', error);
      books = [];
      pagination = null;
    } finally {
      isLoading = false;
    }
  }

  function handlePageChange(e: { page: number }) {
    loadPage(e.page);
  }

  /** 以最新後端資料校正所有歷史記錄的 isAdult（含舊版 false／缺少欄位的記錄） */
  async function hydrateAdultFlags() {
    const records = readingHistoryStore.getAll();
    if (records.length === 0) return;
    try {
      const metas = await getBookAdultFlags(records.map((r) => r.bookId));
      const flags = new Map<string, boolean>();
      for (const meta of metas) {
        flags.set(meta.id, meta.isAdult);
        if (meta.publicId) flags.set(meta.publicId, meta.isAdult);
      }
      for (const record of records) {
        const flag = flags.get(record.bookId);
        if (flag !== undefined && flag !== record.isAdult) {
          readingHistoryStore.patch(record.bookId, { isAdult: flag });
        }
      }
    } catch (error) {
      console.error('Failed to hydrate adult cover flags:', error);
    }
  }

  onMount(() => {
    void hydrateAdultFlags().finally(() => loadPage(currentPage));
  });
</script>

<section class="items-container min-h-[calc(100vh-112px)] w-full rounded-xl bg-white px-10 pt-8">
  <div class="relative z-10 flex items-center justify-between pb-6 border-b border-gray-100">
    <h1 class="text-2xl font-semibold text-gray-800">
      夜讀足跡
    </h1>
  </div>
  <div class="relative z-20 pb-8 pt-8">
    {#if isLoading}
      <BookshelfSkeleton />
    {:else if books.length > 0}
      <div class="space-y-8">
        {#each books as book (book.bookId)}
          <div class="relative flex h-[140px] items-center">
            <a href={`/detail/${book.bookId}`} target="_blank" title={book.bookTitle} class="mr-5 h-[140px] w-[105px] shrink-0 overflow-hidden rounded-md shadow-lg">
              <div class="h-full w-full">
                <AdultCover
                  id={book.bookId}
                  title={book.bookTitle}
                  cover={book.bookCover}
                  isAdult={!!book.isAdult}
                  class="h-full w-full"
                />
              </div>
            </a>
            <div class="flex h-full flex-grow flex-col py-1">
              <a href={`/detail/${book.bookId}`} target="_blank" title={book.bookTitle} class="mb-2 block cursor-pointer text-xl font-medium text-gray-800 hover:text-primary">{book.bookTitle}</a>
              <div class="mb-3 text-sm text-gray-500">
                <span class="text-gray-400">{book.chapterTitle}</span>
              </div>
              <div class="h-10 overflow-hidden text-sm text-gray-600">
                閱讀進度：{book.readProgress}%
              </div>
              <div class="mt-auto flex justify-between text-sm text-gray-500">
                <div class="cursor-pointer hover:text-primary">
                  上次閱讀：{formatRelativeTime(book.lastReadTime)}
                </div>
              </div>
            </div>
            <div class="ml-6 flex w-40 shrink-0 flex-col items-center justify-center">
              {#if book.chapterPublicId != null}
                <a href={`/chapter/${book.bookId}/${book.chapterPublicId}`} target="_blank" title={book.bookTitle} class="mb-2 flex h-9 w-32 items-center justify-center rounded-full bg-primary text-sm text-white hover:bg-red-700">續讀手札</a>
              {:else}
                <a href={`/detail/${book.bookId}`} target="_blank" title={book.bookTitle} class="mb-2 flex h-9 w-32 items-center justify-center rounded-full bg-primary text-sm text-white hover:bg-red-700">續讀手札</a>
              {/if}
            </div>
          </div>
        {/each}
      </div>
      {#if pagination && pagination.totalPages > 1}
        <div class="mt-8">
          <Pagination
            currentPage={pagination.page}
            totalPages={pagination.totalPages}
            onpageChange={handlePageChange}
          />
        </div>
      {/if}
    {:else}
      <div class="flex h-40 items-center justify-center text-gray-500">
        您最近沒有閱讀紀錄。
      </div>
    {/if}
  </div>
</section>
