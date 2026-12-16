<script lang="ts">
  import { catalogueModalStore } from '$lib/stores/catalogueModalStore';
  import { getCatalogue } from '$lib/api';
  import { formatCount, formatRelativeTime } from '$lib/format';
  import type { CatalogueDto, CatalogueChapterDto } from '$lib/types/api';
  import { Sheet, SheetContent } from '$lib/components/ui/sheet/index.ts';
  import { cn } from '$lib/utils.js';

  let { currentChapterId = undefined }: { currentChapterId?: string } = $props();

  let isOpen = $state(false);
  let bookId = $state<string | null>(null);
  let catalogue = $state<CatalogueDto | null>(null);
  let isLoading = $state(true);
  let error = $state<string | null>(null);

  function parseBookIdFromPath() {
    // 支持 /chapter/:bookId/:chapterId
    const match = window.location.pathname.match(/\/chapter\/([^/]+)\//);
    if (match) {
      return match[1];
    }
    return null;
  }

  async function fetchCatalogue() {
    if (!bookId) return;
    isLoading = true;
    error = null;
    try {
      catalogue = await getCatalogue(bookId);
    } catch (e: any) {
      error = e.message;
    } finally {
      isLoading = false;
    }
  }

  $effect(() => {
    const unsubscribe = catalogueModalStore.subscribe((state) => {
      isOpen = state.isOpen;
      if (state.isOpen) {
        bookId = state.bookId || parseBookIdFromPath();
        fetchCatalogue();
      } else {
        catalogue = null;
        bookId = null;
      }
    });
    return unsubscribe;
  });

  function onOpenChange(v: boolean) {
    if (!v) catalogueModalStore.close();
  }

  function isCurrentChapter(chapter: CatalogueChapterDto): boolean {
    return chapter.publicId != null && String(chapter.publicId) === currentChapterId;
  }

  // 目錄資料載入完成且彈窗顯示後，直接定位到當前章節（不出現滾動條滑動動畫）
  $effect(() => {
    if (!isOpen || !catalogue || currentChapterId == null) return;

    requestAnimationFrame(() => {
      const el = document.querySelector<HTMLElement>(
        `[data-chapter-public-id="${currentChapterId}"]`
      );
      el?.scrollIntoView({ block: 'center' });
    });
  });
</script>

<Sheet bind:open={isOpen} onOpenChange={onOpenChange}>
  <SheetContent
    side="right"
    showCloseButton={false}
    class="gap-0 text-base rounded-t-lg shadow-[-5px_0_15px_rgba(0,0,0,0.1)] data-open:animate-none data-closed:animate-none data-[side=right]:top-[120px] data-[side=right]:bottom-0 data-[side=right]:h-auto data-[side=right]:border-l-0 data-[side=right]:sm:max-w-none"
    style="right: calc((100% - var(--reader-page-width, 1124px)) / 2); width: min(792px, var(--reader-page-width, 1124px));"
  >
    <div class="flex items-center justify-between px-6 py-4 border-b border-gray-200">
      <h2 id="catalogue-title" class="text-xl font-semibold">目錄</h2>
      <button onclick={() => catalogueModalStore.close()} class="text-2xl" aria-label="關閉目錄">&times;</button>
    </div>
    <div class="flex-1 overflow-y-auto p-6">
      {#if isLoading}
        <p>載入中...</p>
      {:else if error}
        <p class="text-red-500">{error}</p>
      {:else if catalogue}
        {#each catalogue.volumes as volume}
          <div class="mb-6">
            <h3 class="text-xl font-semibold mb-4 border-l-4 border-red-500 pl-3">{volume.title}</h3>
            <ul class="grid grid-cols-2 gap-x-6 gap-y-2 list-none p-0">
              {#each volume.chapters as chapter}
                {#if bookId && chapter.publicId != null}
                  <a
                    href={`/chapter/${bookId}/${chapter.publicId}`}
                    data-chapter-public-id={chapter.publicId}
                    onclick={() => catalogueModalStore.close()}
                    class={cn(
                      'group flex flex-col justify-center rounded-lg border border-gray-200 px-3 py-1.5 transition-colors duration-200',
                      isCurrentChapter(chapter)
                        ? 'border-red-500 bg-red-50 text-red-500'
                        : 'hover:bg-gray-50',
                    )}
                  >
                    <span class="truncate text-base text-black group-hover:text-primary transition-colors duration-200">{chapter.title}</span>
                    <span class="mt-0.5 flex items-center gap-x-3 text-xs text-gray-400">
                      <span class="font-din">{formatCount(chapter.wordCount)}字</span>
                      <span class="font-din">{chapter.adultRatio > 0 ? `${chapter.adultRatio}%肉` : '無肉'}</span>
                      <span>{formatRelativeTime(chapter.createdAt)}</span>
                    </span>
                  </a>
                {:else if bookId}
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
            </ul>
          </div>
        {/each}
      {/if}
    </div>
  </SheetContent>
</Sheet>
