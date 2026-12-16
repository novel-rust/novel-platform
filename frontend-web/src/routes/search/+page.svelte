<script lang="ts">
    import { onMount } from "svelte";
    import { SITE_TITLE } from "$lib/constants";
    import BookList from "$lib/components/BookList.svelte";
    import AdultCover from "$lib/components/AdultCover.svelte";
    import Pagination from "$lib/components/Pagination.svelte";
    import type { BookSummary } from "$lib/types/api";

    let { data } = $props();

    let keyword = $state(data.keyword || "");
    let results = $state<BookSummary[]>([]);
    let total = $state(0);
    let totalPages = $state(1);
    let currentPage = $state(1);
    let recommendations = $state<BookSummary[]>([]);
    let isLoading = $state(false);
    let hasSearched = $state(false);
    let errorMessage = $state("");
    const initialPage = Number(data.page) > 0 ? Number(data.page) : 1;

    // 避免較慢的舊請求覆蓋較新的搜尋結果
    let requestSeq = 0;

    async function runSearch(page = 1) {
        const q = keyword.trim();
        if (!q) return;

        const seq = ++requestSeq;
        isLoading = true;
        hasSearched = true;
        errorMessage = "";

        try {
            const params = new URLSearchParams({
                q,
                page: String(page),
                pageSize: "20",
            });
            const response = await fetch(
                `/api/reader/search?${params.toString()}`,
            );
            if (!response.ok) {
                throw new Error(`搜尋失敗（HTTP ${response.status}）`);
            }
            const body = await response.json();
            if (seq !== requestSeq) return;

            results = body.items ?? [];
            total = body.pagination?.total ?? results.length;
            totalPages = body.pagination?.totalPages ?? 1;
            currentPage = body.pagination?.page ?? page;

            if (results.length === 0) {
                await loadRecommendations();
            }
        } catch (e) {
            if (seq !== requestSeq) return;
            console.error("Search failed:", e);
            errorMessage =
                e instanceof Error ? e.message : "搜尋失敗，請稍後再試";
            results = [];
            total = 0;
            totalPages = 1;
            currentPage = 1;
        } finally {
            if (seq === requestSeq) isLoading = false;
        }
    }

    async function loadRecommendations() {
        if (recommendations.length > 0) return;
        try {
            const response = await fetch(
                "/api/reader/books?sort=hot&pageSize=4",
            );
            if (!response.ok) return;
            const body = await response.json();
            recommendations = (body.items ?? []).slice(0, 4);
        } catch (e) {
            console.error("Failed to load recommendations:", e);
        }
    }

    function updateUrl(page: number) {
        const params = new URLSearchParams();
        const q = keyword.trim();
        if (q) params.set("keyword", q);
        if (page > 1) params.set("page", String(page));
        const qs = params.toString();
        window.history.replaceState({}, "", `/search${qs ? `?${qs}` : ""}`);
    }

    function handleSubmit(e: Event) {
        e.preventDefault();
        if (!keyword.trim()) return;
        updateUrl(1);
        runSearch(1);
    }

    function handlePageChange(e: { page: number }) {
        updateUrl(e.page);
        runSearch(e.page);
        window.scrollTo({ top: 0, behavior: "smooth" });
    }

    onMount(() => {
        if (keyword.trim()) {
            runSearch(initialPage);
        }
    });
</script>

<svelte:head>
    <title>搜尋 {keyword ? `- ${keyword}` : ""} - {SITE_TITLE}</title>
</svelte:head>

<div class="mx-auto mt-10 pb-20 flex max-w-[1200px] flex-col items-center">
    <form onsubmit={handleSubmit} class="w-full max-w-[640px]">
        <div class="relative">
            <input
                type="text"
                bind:value={keyword}
                placeholder="搜尋書名、作者、簡介、標籤..."
                class="w-full px-4 py-3 pl-12 border border-gray-300 rounded-lg focus:outline-none focus:border-primary focus:ring-1 focus:ring-primary"
            />
            <button
                type="submit"
                class="absolute left-3 top-1/2 -translate-y-1/2 p-1"
            >
                <span class="sr-only">搜尋</span>
                <span class="icon-search text-gray-400"></span>
            </button>
        </div>
    </form>

    <div class="w-full mt-8">
        {#if isLoading}
            <div class="text-center py-10">
                <div
                    class="inline-block animate-spin rounded-full h-8 w-8 border-b-2 border-primary"
                ></div>
                <p class="mt-2 text-gray-500">搜尋中...</p>
            </div>
        {:else if errorMessage}
            <div class="text-center py-10 bg-white rounded-xl">
                <p class="text-red-600">{errorMessage}</p>
            </div>
        {:else if hasSearched}
            {#if results.length > 0}
                <div class="bg-white rounded-xl p-6">
                    <h2 class="text-lg font-medium text-gray-800 mb-4">
                        搜尋結果（共 {total} 筆）
                    </h2>
                    <BookList books={results} />
                    {#if totalPages > 1}
                        <Pagination
                            {totalPages}
                            {currentPage}
                            onpageChange={handlePageChange}
                        />
                    {/if}
                </div>
            {:else}
                <div class="text-center py-10 bg-white rounded-xl">
                    <p class="text-gray-500 mb-4">
                        沒有找到符合「{keyword}」的結果
                    </p>
                    {#if recommendations.length > 0}
                        <p class="text-sm text-gray-400 mb-4">
                            為您推薦以下內容：
                        </p>
                        <div
                            class="grid grid-cols-4 gap-4 max-w-[800px] mx-auto"
                        >
                            {#each recommendations as book (book.id)}
                                <a href={`/detail/${book.id}`} class="block">
                                    <AdultCover
                                        id={book.id}
                                        title={book.title}
                                        cover={book.cover}
                                        isAdult={book.isAdult}
                                        class="w-full h-40 rounded shadow-sm"
                                    />
                                    <p
                                        class="mt-2 text-sm text-gray-700 truncate"
                                    >
                                        {book.title}
                                    </p>
                                </a>
                            {/each}
                        </div>
                    {/if}
                </div>
            {/if}
        {:else}
            <div class="text-center py-10 text-gray-400">
                <p>輸入關鍵字搜尋書籍</p>
            </div>
        {/if}
    </div>
</div>
