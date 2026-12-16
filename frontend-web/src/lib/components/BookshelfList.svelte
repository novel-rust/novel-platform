<script lang="ts">
    import { onMount } from "svelte";
    import BookshelfSkeleton from "./BookshelfSkeleton.svelte";
    import { getAuthToken, getBookshelf, removeFromBookshelf } from "$lib/api";
    import { formatBookStatus } from "$lib/format";
    import { toastStore } from "$lib/stores/toastStore";
    import type { BookshelfItem } from "$lib/types/api";
    import AdultCover from "$lib/components/AdultCover.svelte";
    import Pagination from "$lib/components/Pagination.svelte";

    // 暫時改為 2 以驗證分頁效果；驗證後改回 50
    const PAGE_SIZE = 50;

    let books = $state<BookshelfItem[]>([]);
    let pagination = $state<{
        page: number;
        pageSize: number;
        total: number;
        totalPages: number;
    } | null>(null);
    let isLoading = $state(true);
    let needLogin = $state(false);
    let currentPage = $state(1);
    /** 正在取消收藏的書（public id），用於停用按鈕避免重複請求 */
    let removingId = $state<string | null>(null);

    function formatDate(isoString: string): string {
        if (!isoString) return "";
        const date = new Date(isoString);
        if (Number.isNaN(date.getTime())) return isoString;
        const year = date.getFullYear();
        const month = (date.getMonth() + 1).toString().padStart(2, "0");
        const day = date.getDate().toString().padStart(2, "0");
        return `${year}-${month}-${day}`;
    }

    async function fetchBooks(page: number) {
        if (!getAuthToken()) {
            needLogin = true;
            isLoading = false;
            books = [];
            return;
        }
        isLoading = true;
        try {
            const data = await getBookshelf(page, PAGE_SIZE);
            books = data.items;
            pagination = data.pagination;
            currentPage = data.pagination.page;
        } catch (error: any) {
            if (error?.status === 401) {
                needLogin = true;
            } else {
                console.error("Failed to fetch bookshelf:", error);
            }
            books = [];
        } finally {
            isLoading = false;
        }
    }

    function handlePageChange(e: { page: number }) {
        fetchBooks(e.page);
    }

    /** 從書架移除一本書並即時更新列表與總數。 */
    async function handleRemove(bookId: string) {
        if (removingId) return;
        removingId = bookId;
        try {
            await removeFromBookshelf(bookId);
            books = books.filter((book) => book.id !== bookId);
            if (pagination) {
                const total = Math.max(0, pagination.total - 1);
                pagination = {
                    ...pagination,
                    total,
                    totalPages: Math.ceil(total / pagination.pageSize),
                };
            }
            toastStore.success("已取消收藏");
            // 目前頁被清空時退回上一頁
            if (books.length === 0 && currentPage > 1) {
                await fetchBooks(currentPage - 1);
            }
        } catch (error) {
            console.error("Failed to remove from bookshelf:", error);
            toastStore.error("取消收藏失敗，請稍後再試");
        } finally {
            removingId = null;
        }
    }

    onMount(() => {
        fetchBooks(currentPage);
    });
</script>

<section
    class="items-container min-h-[calc(100vh-112px)] w-full rounded-xl bg-white px-10 pt-8"
>
    <div
        class="relative z-10 flex items-center justify-between pb-6 border-b border-gray-100"
    >
        <h1 class="text-2xl font-semibold text-gray-800">私藏書匣</h1>
        {#if pagination && pagination.total > 0}
            <span class="text-sm text-gray-400">共 {pagination.total} 本</span>
        {/if}
    </div>
    <div class="relative z-20 pb-8 pt-8">
        {#if isLoading}
            <BookshelfSkeleton />
        {:else if needLogin}
            <div
                class="flex h-40 flex-col items-center justify-center gap-3 text-gray-500"
            >
                <span>請先登入以查看您的私藏書匣</span>
                <a
                    href="/login"
                    class="rounded-full bg-primary px-6 py-2 text-sm text-white hover:bg-red-700"
                >
                    前往登入
                </a>
            </div>
        {:else if books.length > 0}
            <div class="space-y-8">
                {#each books as book (book.id)}
                    <div class="relative flex h-[140px] items-center">
                        <a
                            href={`/detail/${book.id}`}
                            target="_blank"
                            title={book.title}
                            class="mr-5 h-[140px] w-[105px] shrink-0 overflow-hidden rounded-md shadow-lg"
                        >
                            <div class="h-full w-full">
                                <AdultCover
                                    id={book.id}
                                    title={book.title}
                                    cover={book.cover}
                                    isAdult={book.isAdult}
                                    class="h-full w-full"
                                />
                            </div>
                        </a>
                        <div class="flex h-full flex-grow flex-col py-1">
                            <a
                                href={`/detail/${book.id}`}
                                target="_blank"
                                title={book.title}
                                class="mb-2 block cursor-pointer text-xl font-medium text-gray-800 hover:text-primary"
                            >
                                {book.title}
                            </a>
                            <div class="mb-3 text-sm text-gray-500">
                                <span class="cursor-pointer hover:text-primary">
                                    {book.author}
                                </span>
                                {#if book.category}
                                    <span class="mx-1">·</span>
                                    <span
                                        title={book.category}
                                        class="cursor-pointer hover:text-primary"
                                    >
                                        {book.category}
                                    </span>
                                {/if}
                                <span class="mx-1">·</span>
                                <span>{formatBookStatus(book.status)}</span>
                            </div>
                            <div
                                class="h-10 overflow-hidden text-sm text-gray-600"
                            >
                                {#if book.lastRead}
                                    閱讀書籤：第{book.lastRead.chapterNum}章 ·
                                    進度 {book.lastRead.progress}%
                                {:else}
                                    尚未開始閱讀
                                {/if}
                            </div>
                            <div
                                class="mt-auto flex justify-between text-sm text-gray-500"
                            >
                                <div class="cursor-pointer hover:text-primary">
                                    最新章節：
                                    {#if book.latestChapter}
                                        <a
                                            href={`/chapter/${book.id}/${book.latestChapter.publicId ?? book.latestChapter.num}`}
                                            target="_blank"
                                            title={book.latestChapter.title}
                                            class="hover:text-primary"
                                        >
                                            {book.latestChapter.title}
                                        </a>
                                    {:else}
                                        <span>暫無章節</span>
                                    {/if}
                                </div>
                            </div>
                        </div>
                        <div
                            class="ml-6 flex w-40 shrink-0 flex-col items-center justify-center"
                        >
                            <div class="mb-3 text-sm text-gray-500">
                                更新於 {formatDate(book.updatedAt)}
                            </div>
                            {#if book.lastRead}
                                <a
                                    href={`/chapter/${book.id}/${book.lastRead.chapterNum}`}
                                    target="_blank"
                                    title={book.title}
                                    class="mb-2 flex h-9 w-32 items-center justify-center rounded-full bg-primary text-sm text-white hover:bg-red-700"
                                >
                                    續讀手札
                                </a>
                            {:else if book.latestChapter}
                                <a
                                    href={`/chapter/${book.id}/${book.latestChapter.publicId ?? book.latestChapter.num}`}
                                    target="_blank"
                                    title={book.title}
                                    class="mb-2 flex h-9 w-32 items-center justify-center rounded-full bg-primary text-sm text-white hover:bg-red-700"
                                >
                                    開始細讀
                                </a>
                            {:else}
                                <a
                                    href={`/detail/${book.id}`}
                                    target="_blank"
                                    title={book.title}
                                    class="mb-2 flex h-9 w-32 items-center justify-center rounded-full bg-primary text-sm text-white hover:bg-red-700"
                                >
                                    查看詳情
                                </a>
                            {/if}
                            <button
                                type="button"
                                onclick={() => handleRemove(book.id)}
                                disabled={removingId === book.id}
                                class="flex h-9 w-32 cursor-pointer items-center justify-center rounded-full bg-gray-100 text-sm text-gray-700 transition-colors hover:bg-[#fef2f2] hover:text-primary disabled:cursor-wait disabled:opacity-60"
                            >
                                取消收藏
                            </button>
                        </div>
                    </div>
                {/each}
            </div>
            {#if pagination && pagination.totalPages > 1}
                <div class="mt-8">
                    <Pagination
                        currentPage={pagination.page}
                        totalPages={pagination.totalPages}
                        onpageChange={handlePageChange}
                    />
                </div>
            {/if}
        {:else}
            <div class="flex h-40 items-center justify-center text-gray-500">
                您的書架是空的。
            </div>
        {/if}
    </div>
</section>
