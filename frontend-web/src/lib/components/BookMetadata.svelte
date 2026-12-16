<script lang="ts">
    import { formatCount, formatRelativeTime } from "$lib/format";
    import { tagColorStyleLight } from "$lib/tagColor";
    import { readingHistoryStore } from "$lib/stores/readingHistoryStore";
    import { toastStore } from "$lib/stores/toastStore";
    import {
        addToBookshelf,
        getAuthToken,
        getShelfStatus,
        getVoteStatus,
        removeFromBookshelf,
        voteBook,
    } from "$lib/api";
    import AdultCover from "$lib/components/AdultCover.svelte";
    import type { BookDetail, ReadingHistoryRecord } from "$lib/types/api";

    let { book }: { book: BookDetail } = $props();

    const isCompleted =
        book.status === "completed" || String(book.status) === "已完結";

    let readingRecord: ReadingHistoryRecord | undefined = $state<
        ReadingHistoryRecord | undefined
    >(undefined);

    let addingToShelf = $state(false);
    let recommending = $state(false);
    // 已心動：防止重複點擊累加
    let recommended = $state(false);
    // 是否已收入私藏：true 時點擊改為取消收藏
    let inShelf = $state(false);
    // 心動動畫觸發計數，每次遞增即重新渲染心形並觸發 CSS 動畫
    let heartTrigger = $state(0);

    $effect(() => {
        const unsubscribe = readingHistoryStore.subscribe((records) => {
            readingRecord = records.find((r) => r.bookId === book.id);
        });
        return unsubscribe;
    });

    // 已登入會員：查詢今天是否已推薦，刷新後仍保持「已心動」禁用狀態。
    $effect(() => {
        if (!getAuthToken()) return;
        let cancelled = false;
        getVoteStatus(book.id)
            .then((res) => {
                if (!cancelled && res.votedToday) recommended = true;
            })
            .catch(() => {
                // 未登入或查詢失敗：忽略，不影響瀏覽
            });
        return () => {
            cancelled = true;
        };
    });

    // 已登入會員：查詢是否已收入私藏，刷新後保持「取消私藏」狀態。
    $effect(() => {
        if (!getAuthToken()) return;
        let cancelled = false;
        getShelfStatus(book.id)
            .then((res) => {
                if (!cancelled) inShelf = res.inShelf;
            })
            .catch(() => {
                // 未登入或查詢失敗：忽略
            });
        return () => {
            cancelled = true;
        };
    });

    const latestUrl = $derived(
        book.latestChapter?.publicId != null
            ? `/chapter/${book.id}/${book.latestChapter.publicId}`
            : "",
    );
    const cpId = $derived(readingRecord?.chapterPublicId ?? null);
    const hasValidHistory = $derived(cpId != null && String(cpId) !== "");
    const continueUrl = $derived(
        hasValidHistory ? `/chapter/${book.id}/${cpId}` : latestUrl,
    );

    async function handleAddToShelf() {
        if (addingToShelf) return;
        if (!getAuthToken()) {
            toastStore.warn("請先登入後再加入私藏");
            return;
        }
        addingToShelf = true;
        try {
            if (inShelf) {
                // 已存在 → 取消收藏
                await removeFromBookshelf(book.id);
                inShelf = false;
                toastStore.success("已取消私藏");
            } else {
                const result = await addToBookshelf(book.id);
                inShelf = true;
                toastStore.success(
                    result.inserted ? "已加入私藏" : "已在私藏中",
                );
            }
        } catch (e: any) {
            const status = e?.status;
            if (status === 401) {
                toastStore.warn("請先登入後再加入私藏");
            } else {
                toastStore.error(
                    inShelf
                        ? "取消私藏失敗，請稍後再試"
                        : "加入私藏失敗，請稍後再試",
                );
            }
        } finally {
            addingToShelf = false;
        }
    }

    async function handleRecommend() {
        if (recommending || recommended) return;
        if (!getAuthToken()) {
            toastStore.warn("請先登入後再留下心動");
            return;
        }
        recommending = true;
        try {
            const result = await voteBook(book.id);
            if (result.already) {
                recommended = true;
                toastStore.info("今天已經心動過了");
            } else {
                recommended = true; // 已心動，禁用按鈕避免重複累加
                heartTrigger += 1; // 觸發由小變大的紅心動畫
                toastStore.success("已留下心動");
            }
        } catch (e: any) {
            const status = e?.status;
            if (status === 401) {
                toastStore.warn("請先登入後再留下心動");
            } else {
                toastStore.error("留下心動失敗，請稍後再試");
            }
        } finally {
            recommending = false;
        }
    }
</script>

<section class="flex">
    <div class="h-[282px] mr-[33px] relative w-[211px] rounded-lg">
        <div class="rounded-lg h-full overflow-hidden relative z-10">
            <AdultCover
                id={book.id}
                title={book.title}
                cover={book.cover}
                isAdult={book.isAdult}
                class="h-full w-full"
                imgClass="cursor-pointer transition-all duration-100 ease-out"
            />
        </div>
        <div class="absolute inset-0 bg-black opacity-10 rounded-lg"></div>
    </div>
    <div class="flex-1">
        <div
            class="flex items-center text-black text-2xl font-semibold font-serif-tw mb-2 mt-3"
        >
            <span>{book.title}</span>
            {#if isCompleted}
                <span
                    class="ml-4 text-[#e60000] bg-[#ffe6e6] border border-[#e60000] rounded-[4px] inline-block px-[6px] py-[1px] text-[14px] font-normal"
                >
                    終章全本
                </span>
            {:else}
                <span
                    class="ml-4 text-[#2687d9] bg-[#e6f3ff] border border-[#2687d9] rounded-[4px] inline-block px-[6px] py-[1px] text-[14px] font-normal"
                >
                    連載未完
                </span>
            {/if}
        </div>
        <div class="text-base text-gray-600 mb-3">
            <span
                role="button"
                tabindex="0"
                class="hover:text-primary transition-colors"
            >
                <i class="icon icon-author mr-1"></i>
                <span>{book.author}</span>
            </span>
        </div>
        <div
            class="flex justify-start flex-wrap items-start mb-3"
            style="row-gap: 10px;"
        >
            {#each book.tags as tag, i}
                {#if book.tagIds?.[i] != null}
                    <a
                        href={`/library?tag=${book.tagIds[i]}`}
                        class="border rounded-lg inline-block mr-[12px] px-[6px] py-[1px] text-sm font-normal no-underline transition-colors duration-200"
                        style={tagColorStyleLight(tag)}
                    >
                        {tag}
                    </a>
                {:else}
                    <span
                        class="border rounded-lg inline-block mr-[12px] px-[6px] py-[1px] text-sm font-normal transition-colors duration-200"
                        style={tagColorStyleLight(tag)}
                    >
                        {tag}
                    </span>
                {/if}
            {/each}
        </div>
        <div class="flex mb-3 justify-start">
            <div class="flex items-baseline text-[#999] text-xs font-normal">
                <span class="text-xl font-bold text-black font-din">
                    {formatCount(book.stats.views)}
                </span>
                <i class="ml-1 text-xs font-normal not-italic">夜讀人次</i>
            </div>
            <div
                class="flex items-baseline text-[#999] text-xs font-normal ml-[16px]"
            >
                <span class="text-xl font-bold text-black font-din">
                    {formatCount(book.stats.recommendations)}
                </span>
                <i class="ml-1 text-xs font-normal not-italic">心動共鳴</i>
            </div>
            <div
                class="flex items-baseline text-[#999] text-xs font-normal ml-[16px]"
            >
                <span class="text-xl font-bold text-black font-din">
                    {formatCount(book.stats.favorites)}
                </span>
                <i class="ml-1 text-xs font-normal not-italic">私藏人數</i>
            </div>
            <div
                class="flex items-baseline text-[#999] text-xs font-normal ml-[16px]"
            >
                <span class="text-xl font-bold text-black font-din">
                    {formatCount(book.wordCount)}
                </span>
                <i class="ml-1 text-xs font-normal not-italic">篇幅字數</i>
            </div>
        </div>
        <div class="flex text-sm font-normal leading-[22px] mb-5 w-[640px]">
            <div class="mr-[24px] max-w-[520px]">
                最新章節：
                {#if book.latestChapter}
                    <a
                        href={latestUrl}
                        title={book.latestChapter.title}
                        target="_blank"
                        class="text-[#666] hover:text-blue-800 pl-[26px] relative"
                    >
                        {book.latestChapter.title}
                    </a>
                {:else}
                    <span class="text-[#666] pl-[26px] relative"></span>
                {/if}
            </div>
            <div>
                <span>{formatRelativeTime(book.updatedAt)}</span>
            </div>
        </div>
        <div class="flex items-center text-[#666] text-sm justify-start">
            {#if readingRecord?.chapterPublicId != null}
                <a
                    href={continueUrl}
                    title={book.title}
                    target="_blank"
                    class="rounded-[20px] text-white cursor-pointer font-medium h-[40px] leading-[40px] mr-[16px] text-center w-[108px] block bg-gradient-to-br from-[#e60000] to-[#ff6114]"
                >
                    續讀手札
                </a>
            {:else}
                <a
                    href={book.readLink || latestUrl}
                    title={book.title}
                    target="_blank"
                    class="rounded-[20px] text-white cursor-pointer font-medium h-[40px] leading-[40px] mr-[16px] text-center w-[108px] block bg-gradient-to-br from-[#e60000] to-[#ff6114]"
                >
                    開始細讀
                </a>
            {/if}
            <span class="relative inline-block">
                <button
                    type="button"
                    class="relative rounded-[20px] {addingToShelf
                        ? 'opacity-70 cursor-not-allowed'
                        : 'cursor-pointer'} font-medium h-[40px] leading-[40px] mr-[16px] text-center w-[108px] border {inShelf
                        ? 'border-primary bg-primary text-white'
                        : 'border-[#999] text-[#666]'} disabled:opacity-70"
                    onclick={handleAddToShelf}
                >
                    {inShelf ? "取消私藏" : "收入私藏"}
                </button>
            </span>
            <span class="relative inline-block">
                <button
                    type="button"
                    class="relative rounded-[20px] {recommending || recommended
                        ? 'opacity-70 cursor-not-allowed'
                        : 'cursor-pointer'} font-medium h-[40px] leading-[40px] mr-[16px] text-center w-[108px] border border-[#999] text-[#666] disabled:opacity-70"
                    onclick={handleRecommend}
                >
                    留下心動
                    {#key heartTrigger}
                        {#if heartTrigger > 0}
                            <div
                                class="absolute top-[-8px] right-[-8px] text-[#e60000] heart-pop"
                                aria-hidden="true"
                            >
                                ❤
                            </div>
                        {/if}
                    {/key}
                </button>
            </span>
        </div>
    </div>
</section>

<style>
    .heart-pop {
        animation: heartPop 0.6s ease-out forwards;
        pointer-events: none;
    }

    @keyframes heartPop {
        0% {
            transform: scale(0);
            opacity: 1;
        }
        60% {
            transform: scale(1.5);
            opacity: 1;
        }
        100% {
            transform: scale(0);
            opacity: 0;
        }
    }
</style>
