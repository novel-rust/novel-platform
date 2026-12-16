<script lang="ts">
    import { formatCount } from "$lib/format";
    import type { BookSummary, StatRankedBook } from "$lib/types/api";
    import AdultCover from "$lib/components/AdultCover.svelte";

    let { newBooks = [], newBooksRank = [] }: {
        newBooks: BookSummary[];
        /** rank 頁「新銳悸動榜」前 10 名（由首頁 loader 帶入） */
        newBooksRank: StatRankedBook[];
    } = $props();

    let isLoading = $state(false);
    let hoveredIndex = $state(0);
</script>

<section class="max-w-[1200px] mx-auto mt-10">
    <div class="flex flex-row gap-8">
        <!-- Left Section: New Books -->
        <div class="w-3/4 flex flex-col">
            <div class="flex items-center mb-2">
                <h2 class="text-2xl font-semibold text-gray-800 font-serif-tw">
                    新墨登場
                </h2>
            </div>
            <div class="grid grid-cols-3 gap-x-5 gap-y-8 mt-6">
                {#if isLoading}
                    {#each Array(9) as _}
                        <div class="flex flex-row gap-4 items-start">
                            <div
                                class="w-[96px] h-[128px] rounded overflow-hidden flex-shrink-0 bg-gray-200 animate-pulse shadow-lg"
                            ></div>
                            <div
                                class="flex-1 overflow-hidden flex flex-col h-[128px]"
                            >
                                <div
                                    class="h-5 bg-gray-200 rounded w-3/4 mb-1"
                                ></div>
                                <div
                                    class="h-4 bg-gray-200 rounded w-full mb-2"
                                ></div>
                                <div
                                    class="h-4 bg-gray-200 rounded w-5/6"
                                ></div>
                                <div
                                    class="h-3 bg-gray-200 rounded w-1/2 mt-auto"
                                ></div>
                            </div>
                        </div>
                    {/each}
                {:else}
                    {#each newBooks as book}
                        <div class="flex flex-row gap-4 items-start">
                            <a
                                href={`/detail/${book.id}`} target="_blank"
                                title={book.title}
                                class="block w-[96px] h-[128px] rounded overflow-hidden flex-shrink-0 shadow-lg"
                            >
                                <AdultCover
                                    id={book.id}
                                    title={book.title}
                                    cover={book.cover}
                                    isAdult={book.isAdult}
                                    class="w-full h-full"
                                />
                            </a>
                            <div
                                class="flex-1 overflow-hidden flex flex-col h-[128px]"
                            >
                                <a
                                    href={`/detail/${book.id}`} target="_blank"
                                    title={book.title}
                                    class="font-semibold text-gray-800 hover:text-primary transition-colors line-clamp-2 mb-1 block"
                                >
                                    {book.title}
                                </a>
                                <p
                                    class="text-xs text-gray-500 line-clamp-3 mb-2"
                                >
                                    {book.description}
                                </p>
                                <div class="text-xs text-gray-400 mt-auto">
                                    <span title={book.author}>
                                        {book.author}
                                    </span>
                                    <span> · </span>
                                    <span title={book.category ?? ""}>
                                        {book.category ?? ""}
                                    </span>
                                </div>
                            </div>
                        </div>
                    {/each}
                {/if}
            </div>
        </div>

        <!-- Right Section: TOP10 New Books Rank -->
        <div class="w-[284px] flex-shrink-0">
            <div class="flex items-center mb-2">
                <h2
                    class="text-2xl font-semibold text-secondary-purple font-serif-tw"
                >
                    新銳悸動榜 <span class="text-xl italic">TOP10</span>
                </h2>
            </div>
            <div class="mt-6 p-4 rounded-lg custom-half-gradient-right">
                {#if isLoading}
                    <ul
                        class="flex flex-col gap-4"
                    >
                        <li>
                            <div class="flex items-center gap-4 text-gray-700">
                                <div
                                    class="flex-1 flex items-center gap-4 h-[69px] overflow-hidden"
                                >
                                    <div class="flex-1 min-w-0">
                                        <div
                                            class="h-5 bg-gray-200 rounded w-3/4 mb-2"
                                        ></div>
                                        <div
                                            class="h-4 bg-gray-200 rounded w-1/2"
                                        ></div>
                                        <div
                                            class="h-4 bg-gray-200 rounded w-1/3"
                                        ></div>
                                    </div>
                                    <div
                                        class="h-full w-[50px] bg-gray-200 rounded"
                                    ></div>
                                </div>
                            </div>
                        </li>
                        {#each Array(9) as _}
                            <li>
                                <div
                                    class="flex items-center gap-4 text-gray-700"
                                >
                                    <div
                                        class="w-6 h-5 bg-gray-200 rounded"
                                    ></div>
                                    <div
                                        class="flex-1 h-4 bg-gray-200 rounded"
                                    ></div>
                                    <div
                                        class="w-1/4 h-4 bg-gray-200 rounded"
                                    ></div>
                                </div>
                            </li>
                        {/each}
                    </ul>
                {:else}
                    <ul
                        class="flex flex-col gap-4"
                    >
                        {#each newBooksRank as book, i}
                            <li>
                                <a
                                    href={`/detail/${book.id}`} target="_blank"
                                    class="flex items-center gap-4 text-gray-700 hover:text-primary transition-colors"
                                    onmouseenter={() => (hoveredIndex = i)}
                                    data-sveltekit-preload-data="false"
                                >
                                    {#if i === hoveredIndex}
                                        <div
                                            class="flex-1 min-w-0 flex items-center gap-4"
                                        >
                                            <div class="flex-1 min-w-0">
                                                <div
                                                    class="flex items-center gap-2"
                                                >
                                                    <div
                                                        class="flex items-center justify-center font-bold rounded-md text-sm flex-shrink-0 {i ===
                                                        0
                                                            ? 'w-12 h-5 bg-rose-500 text-white'
                                                            : 'w-6 h-5 ' +
                                                              (i === 1
                                                                  ? 'bg-orange-500 text-white'
                                                                  : i === 2
                                                                    ? 'bg-blue-500 text-white'
                                                                    : 'bg-gray-200 text-gray-600')}"
                                                    >
                                                        {i === 0
                                                            ? "NO.1"
                                                            : i + 1}
                                                    </div>
                                                    <div
                                                        class="font-semibold text-gray-800 truncate min-w-0 text-base"
                                                    >
                                                        {book.title}
                                                    </div>
                                                </div>
                                                <div
                                                    class="text-gray-500 truncate text-base mt-1 {i === 0 ? 'pl-[56px]' : 'pl-[32px]'}"
                                                >
                                                    {book.author}
                                                </div>
                                                <div
                                                    class="truncate text-base {i === 0 ? 'pl-[56px]' : 'pl-[32px]'}"
                                                >
                                                    <span class="text-sm font-semibold text-secondary-purple font-din">{formatCount(book.metric)}</span>{' '}
                                                    <span class="text-xs text-gray-500">夜讀人次</span>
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
                                        <div
                                            class="flex items-center justify-center font-bold rounded-md text-sm flex-shrink-0 {i ===
                                            0
                                                ? 'w-12 h-5 bg-rose-500 text-white'
                                                : 'w-6 h-5 ' +
                                                  (i === 1
                                                      ? 'bg-orange-500 text-white'
                                                      : i === 2
                                                        ? 'bg-blue-500 text-white'
                                                        : 'bg-gray-200 text-gray-600')}"
                                        >
                                            {i === 0 ? "NO.1" : i + 1}
                                        </div>
                                        <span
                                            class="flex-1 truncate min-w-0 text-base"
                                        >
                                            {book.title}
                                        </span>
                                        <span
                                            class="text-gray-400 truncate text-base font-din"
                                        >
                                            {formatCount(book.metric)}
                                        </span>
                                    {/if}
                                </a>
                            </li>
                        {/each}
                    </ul>
                {/if}
            </div>
        </div>
    </div>
</section>
