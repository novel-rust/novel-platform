<script lang="ts">
  import type { StatRankedBook } from '$lib/types/api';
  import AdultCover from '$lib/components/AdultCover.svelte';
  import { formatBookStatus, formatCount, formatRelativeTime } from '$lib/format';
  import { addToBookshelf, getAuthToken, getShelfStatus, removeFromBookshelf } from '$lib/api';
  import { toastStore } from '$lib/stores/toastStore';

  let {
    books = [],
    metricLabel = '人氣',
    loading = false,
  }: {
    books?: StatRankedBook[];
    metricLabel?: string;
    loading?: boolean;
  } = $props();

  let shelfIds = $state<Set<string>>(new Set());
  let pendingIds = $state<Set<string>>(new Set());

  // 已登入時載入各書是否已在私藏中
  $effect(() => {
    const ids = books.map((book) => book.id);
    if (ids.length === 0 || !getAuthToken()) return;
    let cancelled = false;
    Promise.allSettled(
      ids.map(async (id) => ({ id, inShelf: (await getShelfStatus(id)).inShelf }))
    ).then((results) => {
      if (cancelled) return;
      const next = new Set<string>();
      for (const result of results) {
        if (result.status === 'fulfilled' && result.value.inShelf) {
          next.add(result.value.id);
        }
      }
      shelfIds = next;
    });
    return () => {
      cancelled = true;
    };
  });

  async function toggleShelf(bookId: string) {
    if (!getAuthToken()) {
      toastStore.warn('請先登入後再加入私藏');
      return;
    }
    if (pendingIds.has(bookId)) return;

    const inShelf = shelfIds.has(bookId);
    pendingIds = new Set(pendingIds).add(bookId);
    try {
      if (inShelf) {
        await removeFromBookshelf(bookId);
        const next = new Set(shelfIds);
        next.delete(bookId);
        shelfIds = next;
        toastStore.success('已取消私藏');
      } else {
        const result = await addToBookshelf(bookId);
        const next = new Set(shelfIds);
        next.add(bookId);
        shelfIds = next;
        toastStore.success(result.inserted ? '已加入私藏' : '已在私藏中');
      }
    } catch (e) {
      const status = (e as { status?: number })?.status;
      if (status === 401) {
        toastStore.warn('請先登入後再加入私藏');
      } else {
        toastStore.error(inShelf ? '取消私藏失敗，請稍後再試' : '加入私藏失敗，請稍後再試');
      }
    } finally {
      const next = new Set(pendingIds);
      next.delete(bookId);
      pendingIds = next;
    }
  }
</script>

<section class="space-y-8 pb-8">
  {#if loading}
    <div class="flex h-40 items-center justify-center text-gray-500">載入中…</div>
  {:else if books.length > 0}
    {#each books as book, index (book.id)}
      <div class="relative flex h-[140px] items-center pl-[58px]">
        <div class="rank-number absolute left-0 top-1/2 -translate-y-1/2 text-center font-bold
          w-6 h-5 flex items-center justify-center rounded-md text-sm
          {book.rank === 1 ? 'bg-rose-500 text-white' : ''}
          {book.rank === 2 ? 'bg-orange-500 text-white' : ''}
          {book.rank === 3 ? 'bg-blue-500 text-white' : ''}
          {book.rank > 3 ? 'bg-gray-200 text-gray-600' : ''}
        ">
          {String(book.rank).padStart(2, '0')}
        </div>
        <a href={`/detail/${book.id}`} target="_blank" title={book.title} class="mr-5 h-[140px] w-[105px] shrink-0 overflow-hidden rounded-md shadow-lg">
          <div class="h-full w-full">
            <AdultCover
              id={book.id}
              title={book.title}
              cover={book.cover}
              isAdult={book.isAdult}
              class="h-full w-full"
            />
          </div>
        </a>
        <div class="flex h-full flex-grow flex-col py-1">
          <a href={`/detail/${book.id}`} target="_blank" title={book.title} class="mb-2 block cursor-pointer text-xl font-medium text-gray-800 hover:text-primary">{book.title}</a>
          <div class="mb-3 text-sm text-gray-500">
            <span class="cursor-pointer hover:text-primary">{book.author}</span>
            <span class="mx-1">·</span>
            <span>{formatBookStatus(book.status)}</span>
          </div>
          <div class="h-10 overflow-hidden">
            <span class="line-clamp-2 block cursor-pointer text-sm text-gray-600 hover:text-primary">{book.description || '暫無簡介'}</span>
          </div>
          <div class="mt-auto flex justify-between text-sm text-gray-500">
            <div class="cursor-pointer hover:text-primary">更新於 {formatRelativeTime(book.updatedAt)}</div>
          </div>
        </div>
        <div class="ml-6 flex w-40 shrink-0 flex-col items-center justify-center">
          <div class="mb-4 text-center">
            <span class="text-lg font-semibold text-primary font-din">{formatCount(book.metric)}</span>
            <em class="ml-1 text-sm not-italic text-gray-500">{metricLabel}</em>
          </div>
          <a href={`/detail/${book.id}`} target="_blank" title={book.title} class="mb-2 flex h-9 w-32 items-center justify-center rounded-full bg-primary text-sm text-white hover:bg-red-700">翻閱手記</a>
          <button
            type="button"
            onclick={() => toggleShelf(book.id)}
            disabled={pendingIds.has(book.id)}
            title={shelfIds.has(book.id) ? '點擊取消私藏' : '點擊收入私藏'}
            class="flex h-9 w-32 cursor-pointer items-center justify-center rounded-full text-sm transition-colors disabled:cursor-wait disabled:opacity-60 {shelfIds.has(
              book.id
            )
              ? 'bg-primary/10 text-primary hover:bg-primary/20'
              : 'bg-gray-100 text-gray-700 hover:bg-gray-200'}"
          >
            {pendingIds.has(book.id)
              ? '處理中...'
              : shelfIds.has(book.id)
                ? '取消私藏'
                : '收入私藏'}
          </button>
        </div>
      </div>
    {/each}
  {:else}
    <div class="flex h-40 items-center justify-center text-gray-500">
      沒有找到相關書籍。
    </div>
  {/if}
</section>
