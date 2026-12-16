<script lang="ts">
  import { onMount } from 'svelte';

  let { totalPages = 1, currentPage = 1, onpageChange }: {
    totalPages?: number;
    currentPage?: number;
    onpageChange?: (e: { page: number }) => void;
  } = $props();

  let pages = $state<(number | string)[]>([]);

  function generatePages() {
    const delta = 2;
    const left = currentPage - delta;
    const right = currentPage + delta + 1;
    const range: number[] = [];
    const rangeWithDots: (number | string)[] = [];

    for (let i = 1; i <= totalPages; i++) {
      if (i === 1 || i === totalPages || (i >= left && i < right)) {
        range.push(i);
      }
    }

    let l: number | null = null;
    for (const i of range) {
      if (l) {
        if (i - l === 2) {
          rangeWithDots.push(l + 1);
        } else if (i - l > 2) {
          rangeWithDots.push('...');
        }
      }
      rangeWithDots.push(i);
      l = i;
    }
    pages = rangeWithDots;
  }

  function changePage(page: number | string) {
    if (typeof page === 'number' && page !== currentPage) {
      onpageChange?.({ page });
    }
  }

  onMount(() => {
    generatePages();
  });
</script>

<div class="mt-12 flex flex-wrap items-center justify-center gap-x-4 gap-y-2 text-sm text-gray-600">
  <!-- Prev Button -->
  <button
    type="button"
    class="flex h-8 w-8 items-center justify-center rounded-md border bg-white transition hover:bg-gray-50 disabled:cursor-not-allowed disabled:opacity-50"
    aria-label="上一頁"
    disabled={currentPage === 1}
    onclick={() => changePage(currentPage - 1)}
  >
    <svg class="h-4 w-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M15 19l-7-7 7-7" /></svg>
  </button>

  <!-- Page Numbers -->
  <ul class="flex items-center gap-2">
    {#each pages as page}
      <li>
        {#if typeof page === 'string'}
          <span class="flex h-8 w-8 items-center justify-center">...</span>
        {:else}
          <button
            class="flex h-8 w-8 items-center justify-center rounded-md border transition"
            class:bg-primary={currentPage === page}
            class:text-white={currentPage === page}
            class:border-primary={currentPage === page}
            class:bg-white={currentPage !== page}
            class:hover:bg-gray-50={currentPage !== page}
            aria-label={`前往第${page}頁`}
            onclick={() => changePage(page)}
          >
            {page}
          </button>
        {/if}
      </li>
    {/each}
  </ul>

  <!-- Next Button -->
  <button
    type="button"
    class="flex h-8 w-8 items-center justify-center rounded-md border bg-white transition hover:bg-gray-50 disabled:cursor-not-allowed disabled:opacity-50"
    aria-label="下一頁"
    disabled={currentPage === totalPages}
    onclick={() => changePage(currentPage + 1)}
  >
    <svg class="h-4 w-4" fill="none" viewBox="0 0 24 24" stroke="currentColor"><path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M9 5l7 7-7 7" /></svg>
  </button>
</div>
