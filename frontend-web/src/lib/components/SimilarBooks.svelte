<script lang="ts">
  import { onMount } from 'svelte';
  import { getRelated } from '$lib/api';
  import { formatCount } from '$lib/format';
  import type { BookSummary } from '$lib/types/api';
  import AdultCover from '$lib/components/AdultCover.svelte';

  let { bookId }: { bookId: string } = $props();

  let books = $state<BookSummary[]>([]);
  let isLoading = $state(true);
  let hoveredIndex = $state(0);

  onMount(async () => {
    try {
      books = await getRelated(bookId);
    } catch (error) {
      console.error('Failed to fetch related books:', error);
    } finally {
      isLoading = false;
    }
  });
</script>

<div class="w-full">
  <div class="flex items-center mb-2">
    <h2 class="text-2xl font-semibold text-rose-600 font-serif-tw">相似氣息</h2>
  </div>
  {#if isLoading}
    <div class="mt-6 p-4 rounded-lg bg-gray-100 animate-pulse">
      <ul class="flex flex-col gap-4">
        <li>
          <div class="flex items-center gap-4 text-gray-700">
            <div class="flex-1 flex items-center gap-4 h-[69px] overflow-hidden">
              <div class="flex-1 min-w-0">
                <div class="h-5 bg-gray-200 rounded w-3/4 mb-2"></div>
                <div class="h-4 bg-gray-200 rounded w-1/2"></div>
                <div class="h-4 bg-gray-200 rounded w-1/3"></div>
              </div>
              <div class="h-full w-[50px] bg-gray-200 rounded"></div>
            </div>
          </div>
        </li>
        {#each Array(9) as _}
          <li>
            <div class="flex items-center gap-4 text-gray-700">
              <div class="w-6 h-5 bg-gray-200 rounded"></div>
              <div class="flex-1 h-4 bg-gray-200 rounded"></div>
              <div class="w-1/4 h-4 bg-gray-200 rounded"></div>
            </div>
          </li>
        {/each}
      </ul>
    </div>
  {:else if books.length > 0}
    <div class="mt-6 p-4 rounded-lg bg-gradient-to-b from-[#fdf8f5] to-white">
      <ul class="flex flex-col gap-4">
        {#each books as book, i}
          <li>
            <a href={`/detail/${book.id}`} class="flex items-center gap-4 text-gray-700 hover:text-primary transition-colors" onmouseenter={() => (hoveredIndex = i)}>
              {#if i === hoveredIndex}
                <div class="flex-1 min-w-0 flex items-center gap-4">
                  <div class="flex-1 min-w-0">
                    <div class="flex items-center gap-2">
                      <div class="flex items-center justify-center font-bold rounded-md text-sm flex-shrink-0 {i === 0 ? 'w-12 h-5 bg-rose-500 text-white' : 'w-6 h-5 ' + (i === 1 ? 'bg-orange-500 text-white' : i === 2 ? 'bg-blue-500 text-white' : 'bg-gray-200 text-gray-600')}">{i === 0 ? 'NO.1' : i + 1}</div>
                      <div class="font-semibold text-gray-800 truncate min-w-0 text-base">{book.title}</div>
                    </div>
                    <div class="text-gray-500 truncate text-base mt-1 {i === 0 ? 'pl-[56px]' : 'pl-[32px]'}">{book.author}</div>
                    <div class="truncate text-base {i === 0 ? 'pl-[56px]' : 'pl-[32px]'}">
                      <span class="text-sm font-semibold text-rose-600 font-din">{formatCount(book.stats.recommendations)}</span>{' '}
                      <span class="text-xs text-gray-500">心動共鳴</span>
                    </div>
                  </div>
                  <div class="h-[69px] flex-shrink-0">
                    <AdultCover
                      id={book.id}
                      title={book.title}
                      cover={book.cover}
                      isAdult={book.isAdult}
                      class="h-full w-[52px] rounded shadow-md"
                    />
                  </div>
                </div>
              {:else}
                <div class="flex items-center justify-center font-bold rounded-md text-sm flex-shrink-0 {i === 0 ? 'w-12 h-5 bg-rose-500 text-white' : 'w-6 h-5 ' + (i === 1 ? 'bg-orange-500 text-white' : i === 2 ? 'bg-blue-500 text-white' : 'bg-gray-200 text-gray-600')}">{i === 0 ? 'NO.1' : i + 1}</div>
                <span class="flex-1 truncate min-w-0 text-base">{book.title}</span>
                <span class="text-gray-400 truncate text-base font-din">{formatCount(book.stats.recommendations)}</span>
              {/if}
            </a>
          </li>
        {/each}
      </ul>
    </div>
  {:else}
    <div class="mt-6 p-4 rounded-lg bg-gray-100 text-center text-gray-500">
      暫無推薦
    </div>
  {/if}
</div>
