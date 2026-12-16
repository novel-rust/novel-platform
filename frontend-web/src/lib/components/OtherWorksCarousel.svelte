<script lang="ts">
  import { onMount } from 'svelte';
  import { apiClient, API_ENDPOINTS } from '$lib/api';
  import AdultCover from '$lib/components/AdultCover.svelte';
  import type { Snippet } from 'svelte';

  let { placeholder }: { placeholder?: Snippet } = $props();

  interface Book {
    id: number | string;
    cover: string;
    title: string;
    description: string;
    isAdult?: boolean;
  }

  let books = $state<Book[]>([]);
  let currentIndex = $state(0);
  let isHovering = $state(false);
  let isLoading = $state(true);

  onMount(async () => {
    try {
      const response = await apiClient(API_ENDPOINTS.FOR_YOU);
      if (!response.ok) {
        throw new Error('Failed to fetch other works');
      }
      const data: Book[] = await response.json();
      books = data;
    } catch (error) {
      console.error('Failed to fetch other works:', error);
    } finally {
      isLoading = false;
    }
  });

  function next() {
    if (books.length === 0) return;
    currentIndex = (currentIndex + 1) % books.length;
  }

  function prev() {
    if (books.length === 0) return;
    currentIndex = (currentIndex - 1 + books.length) % books.length;
  }

  let currentBook = $derived(books[currentIndex]);
</script>

{#if isLoading}
  {@render placeholder?.()}
{:else if books.length > 0}
  <div class="w-full mt-5">
    <h2 class="text-2xl font-semibold text-gray-800 mb-4">其他作品</h2>

    <div
      class="relative"
      role="region"
      aria-label="其他作品輪播"
      onmouseenter={() => (isHovering = true)}
      onmouseleave={() => (isHovering = false)}
    >
      <div class="overflow-hidden rounded-lg">
        <div
          class="flex transition-transform duration-300 ease-in-out"
          style="transform: translateX(-{currentIndex * 100}%)"
        >
          {#each books as book (book.id)}
            <div class="w-full flex-shrink-0 p-1">
              <div class="flex gap-4">
                <AdultCover
                  id={book.id}
                  title={book.title}
                  cover={book.cover}
                  isAdult={!!book.isAdult}
                  class="w-[133px] h-[176px] rounded-md flex-shrink-0"
                />
                <div class="flex flex-col overflow-hidden">
                  <div class="line-clamp-4">
                    <h3 class="text-lg font-semibold text-gray-800 mb-2">{book.title}</h3>
                    <p class="text-gray-500 text-sm leading-relaxed">
                      {book.description}
                    </p>
                  </div>
                </div>
              </div>
            </div>
          {/each}
        </div>
      </div>

      <!-- Navigation Buttons -->
      <button
        onclick={prev}
        class="absolute top-1/2 -translate-y-1/2 left-2 bg-black bg-opacity-30 text-white p-2 rounded-full transition-opacity duration-300"
        class:opacity-0={!isHovering}
        class:opacity-100={isHovering}
      >
        &#10094;
      </button>
      <button
        onclick={next}
        class="absolute top-1/2 -translate-y-1/2 right-2 bg-black bg-opacity-30 text-white p-2 rounded-full transition-opacity duration-300"
        class:opacity-0={!isHovering}
        class:opacity-100={isHovering}
      >
        &#10095;
      </button>
    </div>

    <div class="mt-4 flex justify-center">
      {#if currentBook}
        <a
          href={`/add-to-shelf/${currentBook.id}`}
          class="inline-block bg-primary text-white font-semibold px-6 py-2 rounded-full hover:bg-primary-dark transition-colors duration-300"
        >
          收入私藏
        </a>
      {/if}
    </div>
  </div>
{/if}
