<script lang="ts">
  import { onMount } from 'svelte';
  import { apiClient, getForYou } from '$lib/api';
  import AdultCover from '$lib/components/AdultCover.svelte';
  import type { BookSummary } from '$lib/types/api';

  let { limit = null, gridClass = 'grid-cols-7' }: { limit?: number | null; gridClass?: string } = $props();

  let books = $state<BookSummary[]>([]);
  let isLoading = $state(true);

  const pageSize = limit ?? 14;

  /** 後端未就緒或個人化失敗時，降級為原本的熱門書列表。 */
  async function fetchHotFallback() {
    const response = await apiClient(`/api/reader/books?sort=hot&pageSize=${pageSize}`);
    if (!response.ok) {
      throw new Error(`HTTP error! status: ${response.status}`);
    }
    const result = await response.json();
    books = (result.items ?? []).slice(0, pageSize);
  }

  onMount(async () => {
    try {
      // 個人化「猜你喜歡」：登入會員依閱讀／書架推薦，遊客自動回熱榜
      books = (await getForYou(pageSize)).slice(0, pageSize);
    } catch (error) {
      console.error('Failed to fetch for-you books, falling back to hot list:', error);
      try {
        await fetchHotFallback();
      } catch (fallbackError) {
        console.error('Failed to fetch hot books:', fallbackError);
      }
    } finally {
      isLoading = false;
    }
  });
</script>

<div class="relative z-10 w-full pb-[10px]">
  <div class={`max-w-[1200px] mx-auto grid ${gridClass} gap-5`}>
    {#if isLoading}
      {#each Array(limit || 14) as _}
        <div class="group relative rounded-lg bg-gray-200 animate-pulse aspect-[3/4] shadow-lg"></div>
      {/each}
    {:else if books.length > 0}
      {#each books as book}
        <div class="group relative rounded-lg overflow-hidden transition-transform duration-300 ease-in-out hover:scale-105 aspect-[3/4]">
          <a href={`/detail/${book.id}`} title={book.title} target="_blank" class="block w-full h-full">
            <AdultCover
              id={book.id}
              title={book.title}
              cover={book.cover}
              isAdult={!!book.isAdult}
              class="w-full h-full"
              imgClass="shadow-lg"
            />
            <div class="absolute inset-0 bg-black bg-opacity-70 text-white p-5 box-border opacity-0 group-hover:opacity-100 transition-opacity duration-300 ease-in-out flex flex-col justify-center">
              <p class="text-sm leading-normal mb-2.5 line-clamp-3">{book.description}</p>
              <span class="text-xs text-gray-300 absolute bottom-5">{book.author}</span>
            </div>
          </a>
        </div>
      {/each}
    {:else}
      <p class="text-center text-gray-500 col-span-full">暫無推薦內容。</p>
    {/if}
  </div>
</div>
