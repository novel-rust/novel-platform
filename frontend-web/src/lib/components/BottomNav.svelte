<script lang="ts">
  import { onMount } from 'svelte';
  import type { ChapterContentDto } from '$lib/types/api';

  let { bookId = undefined, chapterData }: { bookId?: string; chapterData: ChapterContentDto | null } = $props();

  function handleKeydown(event: KeyboardEvent) {
    if (event.target !== document.body) {
      return;
    }
    switch (event.key) {
      case 'ArrowLeft':
        if (chapterData?.prevChapter != null) {
          window.location.href = `/chapter/${bookId}/${chapterData.prevChapter}`;
        }
        break;
      case 'ArrowRight':
        if (chapterData?.nextChapter != null) {
          window.location.href = `/chapter/${bookId}/${chapterData.nextChapter}`;
        }
        break;
      case ' ': // Space bar
        event.preventDefault();
        window.scrollBy({ top: window.innerHeight * 0.9, behavior: 'smooth' });
        break;
    }
  }

  onMount(() => {
    window.addEventListener('keydown', handleKeydown);
    return () => {
      window.removeEventListener('keydown', handleKeydown);
    };
  });
</script>

{#if chapterData}
  <div class="mt-5">
    <div class="flex justify-between items-center rounded-lg p-4 transition-colors duration-300" style="background-color: var(--reader-bg-main);">
      <a
        href={chapterData.prevChapter != null ? `/chapter/${bookId}/${chapterData.prevChapter}` : '#'}
        class:pointer-events-none={chapterData.prevChapter == null}
        class:opacity-50={chapterData.prevChapter == null}
        class="inline-block flex-grow text-center py-2 px-4 rounded-lg no-underline transition-all duration-200 ease-in-out mx-2 first:ml-0 hover:opacity-80"
        style="background-color: var(--reader-bg-body); color: var(--reader-text);"
      >
        上一章
      </a>
      <a
        href={`/detail/${bookId}#catalogue`}
        class="inline-block flex-grow text-center py-2 px-4 rounded-lg no-underline transition-all duration-200 ease-in-out mx-2 hover:opacity-80"
        style="background-color: var(--reader-bg-body); color: var(--reader-text);"
      >
        書籍頁
      </a>
      <a
        href={chapterData.nextChapter != null ? `/chapter/${bookId}/${chapterData.nextChapter}` : '#'}
        class:pointer-events-none={chapterData.nextChapter == null}
        class:opacity-50={chapterData.nextChapter == null}
        class="inline-block flex-grow text-center py-2 px-4 rounded-lg no-underline transition-all duration-200 ease-in-out mx-2 last:mr-0 hover:opacity-80"
        style="background-color: var(--reader-bg-body); color: var(--reader-text);"
      >
        下一章
      </a>
    </div>
    <div class="mt-4 text-center text-sm transition-colors duration-300" style="color: var(--reader-text); opacity: 0.6;">
      按“键盘左键←”返回上一章 按“键盘右键→”进入下一章 按“空格键”向下滚动
    </div>
  </div>
{/if}
