<script lang="ts">
  import { formatCount, formatRelativeTime } from '$lib/format';
  import { readingHistoryStore } from '$lib/stores/readingHistoryStore';
  import { cn } from '$lib/utils.js';
  import type { BookDetail, CatalogueDto, ReadingHistoryRecord } from '$lib/types/api';

  let { book, catalogue }: { book: BookDetail; catalogue: CatalogueDto } = $props();

  let activeTab = $state<'catalogue' | 'bookinfo'>('catalogue');
  let expanded = $state<boolean[]>(catalogue.volumes.map(() => true));
  let ascending = $state(true);

  function toggleVolume(i: number) {
    expanded = expanded.map((v, idx) => (idx === i ? !v : v));
  }

  function toggleOrder() {
    ascending = !ascending;
  }

  function toggleAll() {
    const target = !expanded.every((v) => v);
    expanded = expanded.map(() => target);
  }

  /** 該書籍的本地閱讀記錄（long-term，localStorage） */
  let historyRecords: ReadingHistoryRecord[] = $state([]);
  let readingRecord: ReadingHistoryRecord | undefined = $state(undefined);

  $effect(() => {
    const unsubscribe = readingHistoryStore.subscribe((records) => {
      historyRecords = records;
      readingRecord = records.find((r) => r.bookId === book.id);
    });
    return unsubscribe;
  });

  /** 該章節是否為使用者正在閱讀的章節 */
  function isReadingChapter(chapterPublicId: number | string | null): boolean {
    if (chapterPublicId == null) return false;
    return readingRecord?.chapterPublicId != null
      && String(readingRecord.chapterPublicId) !== ''
      && String(readingRecord.chapterPublicId) === String(chapterPublicId);
  }
</script>

<div class="w-full mt-10 bg-white rounded-lg px-10 pt-5 pb-[60px]">
  <div class="border-b border-gray-200">
    <nav class="flex -mb-px space-x-8 items-center" aria-label="Tabs">
      <button
        onclick={() => (activeTab = 'catalogue')}
        class="whitespace-nowrap py-4 px-1 border-b-2 font-medium text-lg cursor-pointer"
        class:border-primary={activeTab === 'catalogue'}
        class:border-transparent={activeTab !== 'catalogue'}
        class:text-primary={activeTab === 'catalogue'}
        class:text-gray-500={activeTab !== 'catalogue'}
      >
        章節索引
      </button>
      <button
        onclick={() => (activeTab = 'bookinfo')}
        class="whitespace-nowrap py-4 px-1 border-b-2 font-medium text-lg cursor-pointer"
        class:border-primary={activeTab === 'bookinfo'}
        class:border-transparent={activeTab !== 'bookinfo'}
        class:text-primary={activeTab === 'bookinfo'}
        class:text-gray-500={activeTab !== 'bookinfo'}
      >
        故事緣起
      </button>
      <div class="ml-auto flex items-center gap-2">
        <button
          onclick={toggleOrder}
          aria-label={ascending ? '切換為倒序' : '切換為正序'}
          class="flex items-center gap-2 px-3 py-2.5 rounded-xl border border-gray-200 text-gray-500 text-sm hover:bg-gray-50 transition-colors"
        >
          <span class={ascending ? 'icon-asc' : 'icon-desc'} />
          <span>{ascending ? '正序' : '倒序'}</span>
        </button>
        <button
          onclick={toggleAll}
          aria-label={expanded.every((v) => v) ? '全部收縮' : '全部展開'}
          class="flex items-center justify-center px-3 py-3 rounded-xl border border-gray-200 text-gray-500 hover:bg-gray-50 transition-colors"
        >
          <span class={expanded.every((v) => v) ? 'icon-zoom-out' : 'icon-zoom-in'} />
        </button>
      </div>
    </nav>
  </div>

  <div class="pt-10">
    {#if activeTab === 'catalogue'}
      {#if catalogue.volumes.length > 0}
        <div class="space-y-10">
          {#each catalogue.volumes as volume, i}
            <div>
              <div class="flex items-baseline gap-x-4 mb-4 cursor-pointer select-none" onclick={() => toggleVolume(i)}>
                <h3 class="text-xl font-semibold text-gray-800">{volume.title}</h3>
                <span class="text-sm text-gray-500 font-din">
                  共{volume.chapters.length}章 · 本卷共{volume.chapters.reduce((acc, c) => acc + c.wordCount, 0).toLocaleString('zh-TW')}字
                </span>
                {#if readingRecord && readingRecord.chapterPublicId != null && String(readingRecord.chapterPublicId) !== '' && volume.chapters.some((c) => isReadingChapter(c.publicId))}
                  <a
                    href={`/chapter/${book.id}/${readingRecord.chapterPublicId}`}
                    class="ml-auto text-sm font-medium text-primary hover:underline"
                    title="繼續閱讀"
                  >
                    繼續閱讀
                  </a>
                {:else}
                  <span class="ml-auto text-sm text-gray-400">{expanded[i] ? '收起' : '展開'}</span>
                {/if}
              </div>
              <div class="grid grid-cols-2 gap-x-6 gap-y-2" class:hidden={!expanded[i]}>
                {#each volume.chapters.slice().sort((a, b) => {
                  const diff = (a.num ?? 0) - (b.num ?? 0);
                  return ascending ? diff : -diff;
                }) as chapter}
                  {#if chapter.publicId != null}
                    <a
                      href={`/chapter/${book.id}/${chapter.publicId}`}
                      class={cn(
                        'group relative flex flex-col justify-center rounded-lg border px-3 py-1.5 transition-colors duration-200',
                        isReadingChapter(chapter.publicId)
                          ? 'border-red-500 bg-red-50 text-red-500'
                          : 'border-gray-200 hover:bg-gray-50',
                      )}
                    >
                      {#if readingRecord && isReadingChapter(chapter.publicId)}
                        <span class="absolute right-2 top-2 text-[10px] bg-red-100 text-red-600 rounded-full px-1.5 py-0.5">閱讀中</span>
                      {/if}
                      <span class="truncate text-base text-black group-hover:text-primary transition-colors duration-200">{chapter.title}</span>
                      <span class="mt-0.5 flex items-center gap-x-3 text-xs text-gray-400">
                        <span class="font-din">{formatCount(chapter.wordCount)}字</span>
                        <span class="font-din">{chapter.adultRatio > 0 ? `${chapter.adultRatio}%肉` : '無肉'}</span>
                        <span>{formatRelativeTime(chapter.createdAt)}</span>
                      </span>
                    </a>
                  {:else}
                    <div class="flex flex-col justify-center rounded-lg border border-gray-200 px-3 py-1.5 text-gray-400">
                      <span class="truncate text-base text-gray-500">{chapter.title}</span>
                      <span class="mt-0.5 flex items-center gap-x-3 text-xs text-gray-400">
                        <span class="font-din">{formatCount(chapter.wordCount)}字</span>
                        <span class="font-din">{chapter.adultRatio > 0 ? `${chapter.adultRatio}%肉` : '無肉'}</span>
                        <span>{formatRelativeTime(chapter.createdAt)}</span>
                      </span>
                    </div>
                  {/if}
                {/each}
              </div>
            </div>
          {/each}
        </div>
        {#if readingRecord && readingRecord.chapterPublicId != null && String(readingRecord.chapterPublicId) !== ''}
          <div class="mt-6 pt-4 border-t border-gray-100">
            <div class="flex items-center gap-2 text-sm text-gray-500 mb-2">
              <span class="text-red-500">●</span>
              <span>上次閱讀：{readingRecord.chapterTitle}</span>
            </div>
            <a
              href={`/chapter/${book.id}/${readingRecord.chapterPublicId}`}
              class="inline-flex items-center gap-2 text-sm font-medium text-primary hover:underline"
            >
              繼續閱讀 ↗
            </a>
          </div>
        {/if}
      {:else}
        <div class="text-gray-500">暫無目錄</div>
      {/if}
    {:else}
      {#if (book.description ?? '').trim()}
        <p class="whitespace-pre-line text-base leading-relaxed text-gray-600">{book.description}</p>
      {:else}
        <p class="text-gray-500">暫無簡介</p>
      {/if}
    {/if}
  </div>
</div>
