<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { afterNavigate } from '$app/navigation';
  import Pagination from '$lib/components/Pagination.svelte';
  import BookList from '$lib/components/BookList.svelte';
  import { SITE_TITLE } from '$lib/constants';
  import { getFeaturedTags, getEnabledTags, getReaderBooks } from '$lib/api';
  import type { FeaturedTag, EnabledTag, BookSummary } from '$lib/types/api';
  import { Dialog, DialogContent } from '$lib/components/ui/dialog/index.js';
  import { tagColorStyle } from '$lib/tagColor';
  import { cn } from '$lib/utils.js';

  let books = $state<BookSummary[]>([]);
  let totalPages = $state(1);
  let currentPage = $state(1);
  let isLoading = $state(true);
  let currentSortBy = $state<'hot' | 'word_count' | 'latest' | 'collections'>('hot');
  let showMoreTags = $state(false);
  /** 是否為「經典精選」模式（/library?classic=1） */
  let isClassicMode = $state(false);

  /** 每頁顯示 50 條 */
  const PAGE_SIZE = 50;

  const SORT_OPTIONS = [
    { value: 'hot', label: '夜讀最熱' },
    { value: 'word_count', label: '篇幅最長' },
    { value: 'latest', label: '最新落筆' },
    { value: 'collections', label: '最多私藏' },
  ] as const;

  let featuredTags = $state<FeaturedTag[]>([]);
  let enabledTags = $state<EnabledTag[]>([]);
  let tagsLoading = $state(true);

  /** 目前選中的標籤 ID 陣列（僅用於本地顯示選中狀態，不同步 URL） */
  let selectedTagIds = $state<string[]>([]);

  /** 更新狀態選項（單選；value 對應後端 /books 的 status 參數） */
  const STATUS_OPTIONS = [
    { value: 'all', label: '全部手札' },
    { value: 'ongoing', label: '連載未完' },
    { value: 'completed', label: '終章全本' },
    { value: '7day_update', label: '7日內有更新' },
    { value: 'month_update', label: '月內有更新' },
  ] as const;

  /** 目前選中的更新狀態（單選，預設全部） */
  let selectedStatus = $state<string>('all');

  /** 是否有已選中的標籤 */
  let hasSelectedTags = $derived(selectedTagIds.length > 0);

  /** 自定義彈窗狀態 */
  let showAlert = $state(false);
  let alertMessage = $state('');

  /** 判斷標籤是否已選中 */
  function isTagSelected(tagId: number | string): boolean {
    return selectedTagIds.includes(String(tagId));
  }

  /** 取得選中標籤的名稱 */
  function getSelectedTagName(tagId: number | string): string {
    return [...featuredTags, ...enabledTags].find((tag) => String(tag.id) === String(tagId))?.name ?? '';
  }

  /** 切換標籤選中狀態（多選）：已選中的點擊會取消，未選中的點擊後加入；最多選10個 */
  function toggleTag(tagId: number | string) {
    const id = String(tagId);
    if (isTagSelected(id)) {
      // 已被選中的標籤，再次點擊則取消選擇
      selectedTagIds = selectedTagIds.filter((tid) => tid !== id);
      reloadList();
      return;
    }
    if (selectedTagIds.length >= 10) {
      alertMessage = '最多只能選擇 10 個標籤';
      showAlert = true;
      return;
    }
    selectedTagIds = [...selectedTagIds, id];
    reloadList();
  }

  /** 切換更新狀態（單選）：直接以目前狀態刷新列表，不變更 URL */
  function selectStatus(status: string) {
    if (selectedStatus === status) return;
    selectedStatus = status;
    reloadList();
  }

  /**
   * 以真實讀者端 API 載入書庫列表。
   * 標籤以 `tag=1,2,3`（OR）、狀態以 `status=ongoing` 傳遞，每頁 50 條。
   */
  async function reloadList(targetPage = 1) {
    isLoading = true;
    try {
      const data = await getReaderBooks({
        page: targetPage,
        pageSize: PAGE_SIZE,
        sort: currentSortBy,
        status: selectedStatus,
        tagIds: selectedTagIds,
        classic: isClassicMode,
      });
      books = data.items;
      totalPages = data.pagination.totalPages || 1;
      currentPage = data.pagination.page || targetPage;
    } catch (e) {
      console.error('Failed to load books:', e);
      books = [];
      totalPages = 1;
      currentPage = 1;
    } finally {
      isLoading = false;
    }
  }

  function selectSort(sort: typeof currentSortBy) {
    if (currentSortBy === sort) return;
    currentSortBy = sort;
    reloadList(1);
  }

  async function loadTags() {
    // 標籤（真實後端；失敗時保持空陣列，不影響書籍列表）
    try {
      featuredTags = await getFeaturedTags();
    } catch (e) {
      console.error('Failed to fetch featured tags:', e);
    }
    try {
      enabledTags = await getEnabledTags();
    } catch (e) {
      console.error('Failed to fetch enabled tags:', e);
    }
    tagsLoading = false;
  }

  // 從 URL 參數同步選中的標籤與更新狀態（由頁眉二級菜單等外部連結進入時）
  function syncFiltersFromUrl() {
    const rawTags = page.url.searchParams.get('tag');
    selectedTagIds = rawTags ? rawTags.split(',').filter(Boolean) : [];

    const rawStatus = page.url.searchParams.get('status');
    const isValidStatus = STATUS_OPTIONS.some((option) => option.value === rawStatus);
    selectedStatus = rawStatus && isValidStatus ? rawStatus : 'all';

    const rawClassic = page.url.searchParams.get('classic');
    isClassicMode = rawClassic === '1' || rawClassic === 'true';
  }

  // 首次載入：同步 URL 篩選、抓標籤、載入第一頁
  let lastSearchKey = '';
  onMount(() => {
    lastSearchKey = page.url.search;
    syncFiltersFromUrl();
    void loadTags();
    reloadList(1);
  });

  // 監聽導航變化（頁眉導航欄二級菜單跳轉時）；同一 URL 不重複載入
  afterNavigate(() => {
    if (page.url.search === lastSearchKey) return;
    lastSearchKey = page.url.search;
    syncFiltersFromUrl();
    reloadList(1);
  });

  // 依 group_name 分組（後端已依 group_sort_order 排序，插入順序即分組順序）
  let groupedTags = $derived(
    enabledTags.reduce<Record<string, EnabledTag[]>>((acc, tag) => {
      (acc[tag.groupName] ||= []).push(tag);
      return acc;
    }, {})
  );
</script>

<svelte:head>
  <title>{isClassicMode ? '經典精選' : '藏書閣'} - {SITE_TITLE}</title>
</svelte:head>

<div class="mx-auto mt-10 pb-20 flex max-w-[1200px] justify-between">
  <aside class="w-[263px]">
    <section class="rounded-xl bg-white px-6 pt-[29px]" style={showMoreTags ? 'height: auto;' : 'height: 660px;'}>
      <div class="flex items-center pb-[29px] text-lg font-medium text-text-main">
        <span class="icon-library text-2xl text-primary"></span>
        <a href="/library" class="ml-2">{isClassicMode ? '經典精選' : '藏書閣'}</a>
      </div>
      <div class="mt-5">
        <div class="mb-5">
          <div class="mb-2.5 text-base font-medium text-text-main">情緒關鍵字</div>
          <div class="flex flex-wrap gap-2">
            {#if tagsLoading}
              <div class="h-6 w-24 bg-gray-200 rounded animate-pulse"></div>
            {:else}
              {#each featuredTags as tag}
                <button
                  type="button"
                  onclick={() => toggleTag(tag.id)}
                  class={cn(
                    'inline-flex relative rounded px-3 py-1.5 text-sm no-underline transition-colors duration-200 ease-in-out',
                    isTagSelected(tag.id)
                      ? 'bg-primary/5 text-primary'
                      : 'text-gray-600 hover:bg-primary/5 hover:text-primary',
                  )}
                >
                  {tag.name}
                  {#if isTagSelected(tag.id)}
                    <span class="absolute right-1 top-1 text-[10px] text-red-500 font-bold">✓</span>
                  {/if}
                </button>
              {/each}
            {/if}
          </div>
          <button onclick={() => (showMoreTags = true)} class="mt-2 inline-flex rounded px-3 py-1.5 text-sm text-primary no-underline transition-colors duration-200 ease-in-out hover:bg-primary/5">展示更多</button>
        </div>

        <!-- 展示更多彈窗：按分組顯示所有已啟用標籤 -->
        <Dialog bind:open={showMoreTags}>
          <DialogContent
            showCloseButton={false}
            class="flex flex-col w-[800px] max-w-[calc(100vw-2rem)] sm:max-w-[800px] max-h-[calc(100vh-400px)] rounded-xl p-0 gap-0 overflow-hidden data-open:animate-none data-closed:animate-none"
          >
            <div class="flex shrink-0 items-center justify-between px-6 py-5 border-b border-gray-200">
              <h3 class="text-lg font-medium text-text-main">所有情緒關鍵字</h3>
              <button onclick={() => (showMoreTags = false)} class="text-gray-400 hover:text-gray-600 text-xl leading-none cursor-pointer" aria-label="關閉">×</button>
            </div>
            <div class="flex-1 min-h-0 overflow-y-auto px-6 py-5">
              {#if tagsLoading}
                <div class="text-sm text-gray-500 p-2">載入中...</div>
              {:else}
                {#each Object.entries(groupedTags) as [group, tags]}
                  <div class="mb-4 last:mb-0">
                    <div class="mb-2 text-sm font-medium text-gray-700">{group}</div>
                    <div class="flex flex-wrap gap-2">
                      {#each tags as tag}
                        <button
                          type="button"
                          onclick={() => toggleTag(tag.id)}
                          class={cn(
                            'inline-flex items-center relative rounded-full border px-3 py-1.5 text-sm no-underline transition-colors duration-200',
                            isTagSelected(tag.id)
                              ? 'bg-primary/5 text-primary border-primary'
                              : 'border-current text-gray-600 hover:bg-primary/5 hover:text-primary',
                          )}
                          style={tagColorStyle(tag.name)}
                        >
                          {tag.name}
                          {#if isTagSelected(tag.id)}
                            <span class="absolute right-1 top-1 text-[10px] text-red-500 font-bold">✓</span>
                          {/if}
                        </button>
                      {/each}
                    </div>
                  </div>
                {/each}
              {/if}
            </div>
            <div class="flex shrink-0 items-center justify-end px-6 py-4 border-t border-gray-200">
              <button onclick={() => (showMoreTags = false)} class="rounded-lg border border-gray-200 px-4 py-1.5 text-sm text-gray-600 cursor-pointer transition-colors duration-200 ease-in-out hover:border-primary hover:bg-primary/5 hover:text-primary">關閉</button>
            </div>
          </DialogContent>
        </Dialog>

        <div class="mb-5">
           <div class="mb-2.5 text-base font-medium text-text-main">連載進度</div>
          <div class="flex flex-wrap gap-2">
            {#each STATUS_OPTIONS as option}
              <button
                type="button"
                onclick={() => selectStatus(option.value)}
                aria-pressed={selectedStatus === option.value}
                class={cn(
                  'inline-flex rounded px-3 py-1.5 text-sm no-underline transition-colors duration-200 ease-in-out',
                  selectedStatus === option.value
                    ? 'bg-primary/5 text-primary'
                    : 'text-gray-600 hover:bg-primary/5 hover:text-primary',
                )}
              >
                {option.label}
              </button>
            {/each}
          </div>
        </div>
      </div>
    </section>
  </aside>
  <div class="w-[914px]">
    <section class="min-h-[calc(100vh-112px)] w-[948px] rounded-xl bg-white px-10 pt-8">
      <div class="relative z-20 pb-8">
        <div class="mb-2 border-b border-gray-100">
          <div class="flex text-base font-normal leading-[42px] text-gray-600">
            {#each SORT_OPTIONS as option}
              <button
                type="button"
                onclick={() => selectSort(option.value)}
                aria-pressed={currentSortBy === option.value}
                class="relative mr-6 cursor-pointer transition-colors hover:text-primary {currentSortBy === option.value
                  ? "text-primary after:absolute after:left-0 after:bottom-0 after:w-full after:h-[2px] after:bg-primary after:content-['']"
                  : ''}"
              >
                {option.label}
              </button>
            {/each}
          </div>
        </div>
        {#if isLoading}
          <div class="mt-6 space-y-4">
            {#each Array(6) as _}
              <div class="flex items-start space-x-4 animate-pulse">
                <div class="w-24 h-32 bg-gray-200 rounded"></div>
                <div class="flex-1 space-y-2">
                  <div class="h-4 w-3/4 bg-gray-200 rounded"></div>
                  <div class="h-3 w-1/2 bg-gray-200 rounded"></div>
                  <div class="h-3 w-full bg-gray-200 rounded"></div>
                </div>
              </div>
            {/each}
          </div>
        {:else}
          <BookList books={books} />
          {#if totalPages > 1}
            <Pagination
              totalPages={totalPages}
              currentPage={currentPage}
              onpageChange={(e) => reloadList(e.page)}
            />
          {/if}
        {/if}
      </div>
    </section>
  </div>
</div>

<!-- 自定義提示彈窗 -->
<Dialog bind:open={showAlert}>
  <DialogContent showCloseButton={false} class="sm:max-w-md rounded-lg p-6 text-base data-open:animate-none data-closed:animate-none">
    <div class="mb-4 text-gray-800">{alertMessage}</div>
    <div class="flex justify-end">
      <button
        onclick={() => (showAlert = false)}
        class="h-auto px-4 py-2 rounded-md text-gray-700 bg-gray-100 hover:bg-gray-200 border-0"
      >
        確定
      </button>
    </div>
  </DialogContent>
</Dialog>
