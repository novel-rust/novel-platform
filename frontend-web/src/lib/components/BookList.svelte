<script lang="ts">
  import AdultCover from '$lib/components/AdultCover.svelte';
  import { formatBookStatus, formatCount, formatRelativeTime } from '$lib/format';
  import type { BookSummary } from '$lib/types/api';

  interface Props {
    books?: BookSummary[];
  }

  let { books = [] }: Props = $props();

  function chapterUrl(book: BookSummary): string | null {
    if (!book.latestChapter) return null;
    const id = book.latestChapter.publicId ?? book.latestChapter.num;
    return `/chapter/${book.id}/${id}`;
  }
</script>

{#if books.length > 0}
  <div class="mt-6 grid grid-cols-2 gap-x-8 gap-y-6">
    {#each books as book (book.id)}
      <div class="flex items-start space-x-4">
        <a
          href={`/detail/${book.id}`} target="_blank"
          class="flex-shrink-0 w-24 h-32 rounded overflow-hidden shadow-sm"
        >
          <AdultCover
            id={book.id}
            title={book.title}
            cover={book.cover}
            isAdult={book.isAdult}
            class="h-full w-full"
          />
        </a>
        <div class="flex flex-col flex-grow mt-1 min-w-0">
          <a
            href={`/detail/${book.id}`} target="_blank"
            class="text-base font-semibold text-gray-800 hover:text-primary transition-colors truncate"
          >
            {book.title}
          </a>
          <div class="text-xs text-gray-500 mt-2 flex items-center flex-wrap gap-x-3">
            <span>{book.author}</span>
            {#if book.category}
              <span>·</span>
              {#if book.categoryTagId != null}
                <a
                  href={`/library?tag=${book.categoryTagId}`}
                  class="hover:text-primary transition-colors"
                >
                  {book.category}
                </a>
              {:else}
                <span>{book.category}</span>
              {/if}
            {/if}
            <span>·</span>
            <span>{formatBookStatus(book.status)}</span>
            <span>·</span>
            <span>{formatCount(book.wordCount)}</span>
          </div>
          {#if book.description}
            <a
              href={`/detail/${book.id}`} target="_blank"
              class="text-xs text-gray-600 mt-3 hover:text-primary transition-colors line-clamp-2"
            >
              {book.description}
            </a>
          {/if}
          <div class="text-xs text-gray-500 mt-3 flex items-center justify-between">
            {#if chapterUrl(book)}
              <a
                href={chapterUrl(book)} target="_blank"
                class="hover:text-primary transition-colors truncate max-w-xs"
              >
                最新：{book.latestChapter?.title}
              </a>
            {:else}
              <span class="text-gray-400">暫無章節</span>
            {/if}
            <span class="text-xs text-gray-400 flex-shrink-0">
              {formatRelativeTime(book.updatedAt)}
            </span>
          </div>
        </div>
      </div>
    {/each}
  </div>
{:else}
  <div class="flex items-center justify-center h-64">
    <p class="text-gray-500">暫無書籍資料。</p>
  </div>
{/if}
