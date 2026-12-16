<script lang="ts">
    import { formatCount } from "$lib/format";
    import type { CuratedGroup, StatRankedBook } from "$lib/types/api";
    import AdultCover from "$lib/components/AdultCover.svelte";

    let { strongly = null, ranked = [] }: {
        strongly: CuratedGroup | null;
        /** rank 頁「心動共鳴榜」前 10 名（由首頁 loader 帶入） */
        ranked?: StatRankedBook[];
    } = $props();

    let featuredBook = strongly?.featured ?? null;
    let recommendedBooks = strongly?.recommended ?? [];
    let rankedBooks = $derived(ranked);
    let isLoading = $state(false);
    let hoveredIndex = $state(0);
</script>

<section class="max-w-[1200px] mx-auto mt-10">
    <div class="flex flex-row gap-8">
        <!-- Left Section -->
        <div class="w-1/4 flex flex-col">
            <div class="flex items-center mb-2">
                <h2 class="text-2xl font-semibold text-gray-800 font-serif-tw">
                    主編私藏
                </h2>
            </div>
            {#if isLoading}
                <div
                    class="mt-[66px] flex-1 rounded-lg bg-gray-100 animate-pulse p-5"
                >
                    <div
                        class="mt-[-66px] w-[192px] h-[256px] mx-auto rounded-lg bg-gray-200 shadow-lg"
                    ></div>
                    <div class="flex flex-col items-center text-center mt-4">
                        <div class="h-6 bg-gray-200 rounded w-3/4 mb-2"></div>
                        <div class="h-4 bg-gray-200 rounded w-1/2"></div>
                        <div class="h-4 bg-gray-200 rounded w-full mt-3"></div>
                        <div class="h-4 bg-gray-200 rounded w-5/6 mt-2"></div>
                        <div class="h-4 bg-gray-200 rounded w-3/4 mt-2"></div>
                    </div>
                </div>
            {:else if featuredBook}
                <div
                    class="mt-[66px] flex-1 rounded-lg custom-half-gradient p-5"
                >
                    <div class="mt-[-66px]">
                        <a
                            href={`/detail/${featuredBook.id}`} target="_blank"
                            title={featuredBook.title}
                            class="block w-[192px] mx-auto rounded-lg overflow-hidden shadow-lg"
                        >
                            <AdultCover
                                id={featuredBook.id}
                                title={featuredBook.title}
                                cover={featuredBook.cover}
                                isAdult={featuredBook.isAdult}
                                class="w-full h-[256px]"
                            />
                        </a>
                    </div>
                    <div class="flex flex-col items-center text-center mt-4">
                        <a
                            href={`/detail/${featuredBook.id}`} target="_blank"
                            class="text-xl font-bold text-gray-800 hover:text-primary transition-colors line-clamp-2"
                        >
                            {featuredBook.title}
                        </a>
                        <span class="text-base text-gray-500 block mt-2">
                            {featuredBook.author}
                        </span>
                        <p class="text-sm text-gray-600 mt-3 line-clamp-3">
                            {featuredBook.description ?? ""}
                        </p>
                    </div>
                </div>
            {:else}
                <div
                    class="mt-[66px] flex-1 rounded-lg bg-gray-100 flex items-center justify-center text-gray-400"
                >
                    暫無推薦
                </div>
            {/if}
        </div>

        <!-- Center Section -->
        <!-- content-start 必要：父層 align-items:stretch 會把此欄拉高，
         flex-wrap 預設 align-content:stretch 會把多餘高度分配到行與行之間（行距被撐開 100+px） -->
        <div class="w-1/2 flex flex-wrap content-start gap-4 mt-[60px]">
            {#if isLoading}
                {#each Array(6) as _}
                    <div
                        class="flex flex-row gap-4 items-start h-[128px] overflow-hidden bg-gray-100 animate-pulse rounded flex-[0_0_calc(50%-12px)]"
                    >
                        <div
                            class="w-[96px] h-[128px] bg-gray-200 rounded shadow-lg"
                        ></div>
                        <div
                            class="flex-1 overflow-hidden flex flex-col justify-center"
                        >
                            <div
                                class="h-5 bg-gray-200 rounded w-3/4 mb-2"
                            ></div>
                            <div
                                class="h-4 bg-gray-200 rounded w-full mb-1"
                            ></div>
                            <div class="h-4 bg-gray-200 rounded w-5/6"></div>
                            <div
                                class="h-3 bg-gray-200 rounded w-1/2 mt-2"
                            ></div>
                        </div>
                    </div>
                {/each}
            {:else}
                {#each recommendedBooks as book}
                    <div
                        class="flex flex-row gap-4 items-start h-[128px] overflow-hidden flex-[0_0_calc(50%-12px)]"
                    >
                        <a
                            href={`/detail/${book.id}`} target="_blank"
                            class="block shadow-lg rounded overflow-hidden w-[96px] h-[128px]"
                        >
                            <AdultCover
                                id={book.id}
                                title={book.title}
                                cover={book.cover}
                                isAdult={book.isAdult}
                                class="w-full h-full"
                            />
                        </a>
                        <div class="flex-1 overflow-hidden relative h-full">
                            <a
                                href={`/detail/${book.id}`} target="_blank"
                                class="font-semibold text-gray-800 hover:text-primary transition-colors line-clamp-2 mb-2"
                            >
                                {book.title}
                            </a>
                            <p class="text-xs text-gray-500 line-clamp-2">
                                {book.description ?? ""}
                            </p>
                            <div
                                class="text-xs text-gray-400 absolute bottom-0"
                            >
                                <span>{book.author}</span>
                                <span>·</span>
                                <span>{book.category ?? ""}</span>
                            </div>
                        </div>
                    </div>
                {/each}
            {/if}
        </div>

        <!-- Right Section -->
        <div class="w-[284px] flex-shrink-0">
            <div class="flex items-center mb-2">
                <h2 class="text-2xl font-semibold text-rose-600 font-serif-tw">
                    心動共鳴榜 <span class="text-xl italic">TOP10</span>
                </h2>
            </div>
            {#if isLoading}
                <div class="mt-6 p-4 rounded-lg bg-gray-100 animate-pulse">
                    <ul class="flex flex-col gap-4">
                        <li>
                            <div class="flex items-center gap-4 text-gray-700">
                                <div
                                    class="flex-1 flex items-center gap-4 h-[69px] overflow-hidden"
                                >
                                    <div class="flex-1">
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
                </div>
            {:else}
                <div class="mt-6 p-4 rounded-lg custom-half-gradient-right">
                    <ul
                        class="flex flex-col gap-4"
                    >
                        {#each rankedBooks as book, i}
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
                                                    <span class="text-sm font-semibold text-rose-600 font-din">{formatCount(book.metric)}</span>{' '}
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
                </div>
            {/if}
        </div>
    </div>
</section>
