<script lang="ts">
    import { privacyModeStore } from '$lib/stores/toggleStore';

    let { chapterData = null }: { chapterData?: any } = $props();
</script>

{#if chapterData}
    <div
        class="min-h-[60vh] pt-6 pb-6 rounded-lg transition-colors duration-300"
        style="background-color: var(--reader-bg-main); font-family: var(--reader-font-family);"
    >
        <!-- Wrapper for padded content -->
        <div class="px-[72px]">
            {#if chapterData.bookTitle}
                <div class="mb-4 text-left">
                    <a
                        href={`/detail/${chapterData.bookId}`}
                        class="text-sm font-medium text-gray-500 hover:underline"
                    >
                        《{chapterData.bookTitle}》
                    </a>
                </div>
            {/if}
            <div
                class="h-[180px] border-b border-dashed border-gray-300 flex flex-col items-center justify-center text-center mb-8"
                style="color: var(--reader-text);"
            >
                <h1 class="text-3xl font-bold mb-8">
                    {chapterData.chapterTitle}
                </h1>
                <div class="text-sm" style="opacity: 0.7;">
                    <span>執筆人：{chapterData.author}</span>
                    <span class="mx-2">|</span>
                    <span>篇幅字數：{chapterData.wordCount}</span>
                    <span class="mx-2">|</span>
                    <span>落筆時間：{chapterData.updatedAt}</span>
                </div>
            </div>

            <div
                class="chapter-content pb-[60px]"
                class:privacy-blurred={$privacyModeStore}
                style="color: var(--reader-text); font-size: var(--reader-font-size);"
            >
                {@html chapterData.contentHtml}
            </div>
        </div>
    </div>
{/if}

<style>
    .chapter-content {
        transition: filter 200ms ease-in-out;
    }

    /* 隱私模式：正文模糊，並禁止選取，避免旁人直接閱讀 */
    .chapter-content.privacy-blurred {
        filter: blur(6px);
        user-select: none;
        pointer-events: none;
    }
</style>
