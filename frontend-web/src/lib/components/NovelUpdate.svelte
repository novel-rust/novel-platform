<script lang="ts">
  import { onMount } from 'svelte';
  import NovelUpdateSkeleton from './NovelUpdateSkeleton.svelte';
  import { getFeaturedTags, getUpdates } from '$lib/api';
  import { formatCount, formatRelativeTime } from '$lib/format';
  import type { BookSummary, FeaturedTag } from '$lib/types/api';

  let activeTab = $state('recentUpdate');
  let activeCategoryId = $state<number | null>(null);

  let novelUpdates = $state<BookSummary[]>([]);
  let tags = $state<FeaturedTag[]>([]);
  let categoriesLoading = $state(true);
  let tabIndicatorLeft = $state('0px');
  let loading = $state(true);

  let recentUpdateTab = $state<HTMLButtonElement | undefined>(undefined);
  let recentCompletedTab = $state<HTMLButtonElement | undefined>(undefined);

  $effect(() => {
    if (activeTab === 'recentUpdate' && recentUpdateTab) {
      tabIndicatorLeft = `${recentUpdateTab.offsetLeft}px`;
    } else if (activeTab === 'recentCompleted' && recentCompletedTab) {
      tabIndicatorLeft = `${recentCompletedTab.offsetLeft}px`;
    }
  });

  async function fetchTags() {
    categoriesLoading = true;
    try {
      tags = await getFeaturedTags();
    } catch (error) {
      console.error('Failed to fetch featured tags:', error);
      tags = [];
    } finally {
      categoriesLoading = false;
    }
  }

  async function fetchUpdates() {
    loading = true;
    try {
      const status = activeTab === 'recentCompleted' ? 'completed' : 'all';
      const response = await getUpdates(activeCategoryId, status);
      novelUpdates = response.items;
    } catch (error) {
      console.error('Failed to fetch updates:', error);
      novelUpdates = [];
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    fetchTags();
    fetchUpdates();
  });

  function handleTabChange(tab: 'recentUpdate' | 'recentCompleted') {
    activeTab = tab;
    activeCategoryId = null;
    fetchUpdates();
  }

  function handleCategoryChange(tagId: number | null) {
    activeCategoryId = tagId;
    fetchUpdates();
  }
</script>

{#if loading}
  <NovelUpdateSkeleton />
{:else}
  <section class="w-[1200px] mx-auto mt-10 pb-20">
    <div class="relative h-[50px] leading-[50px] border-b border-[#f0f0f0] mb-5">
      <div class="flex justify-center relative gap-5">
        <button
          class="w-[100px] text-center text-[19px] cursor-pointer relative z-10 font-serif-tw"
          class:text-[#e64d2e]={activeTab === 'recentUpdate'}
          onclick={() => handleTabChange('recentUpdate')}
          bind:this={recentUpdateTab}
        >
          深夜新章
        </button>
        <button
          class="w-[100px] text-center text-[19px] cursor-pointer relative z-10 font-serif-tw"
          class:text-[#e64d2e]={activeTab === 'recentCompleted'}
          onclick={() => handleTabChange('recentCompleted')}
          bind:this={recentCompletedTab}
        >
          新近終章
        </button>
        <div
          class="absolute bottom-0 left-0 h-[2px] bg-[#e64d2e] z-0 w-[100px] transition-all duration-300"
          style="left: {tabIndicatorLeft};"
        ></div>
      </div>
    </div>

    <div class="flex justify-between items-center mb-5">
      <div class="flex gap-5">
        {#if categoriesLoading}
          {#each Array(7) as _}
            <div class="h-6 w-20 bg-gray-200 rounded animate-pulse"></div>
          {/each}
        {:else}
          <button
            class="cursor-pointer text-base text-[#333]"
            class:text-[#e64d2e]={activeCategoryId === null}
            class:font-bold={activeCategoryId === null}
            onclick={() => handleCategoryChange(null)}
          >
            全部
          </button>
          {#each tags as tag}
            <button
              class="cursor-pointer text-base text-[#333]"
              class:text-[#e64d2e]={activeCategoryId === tag.id}
              class:font-bold={activeCategoryId === tag.id}
              onclick={() => handleCategoryChange(tag.id)}
            >
              {tag.name}
            </button>
          {/each}
        {/if}
      </div>
    </div>

    <div>
      <div class="w-full border border-[#ebeef5] rounded overflow-hidden">
        <div>
          <table cellspacing="0" cellpadding="0" border="0" class="w-full">
            <colgroup>
              <col width="120" />
              <col width="355" />
              <col width="365" />
              <col width="100" />
              <col width="80" />
              <col width="180" />
            </colgroup>
            <thead>
              <tr>
                <th colspan="1" rowspan="1" class="bg-[#f5f7fa] text-[#909399] font-bold py-3 text-left">
                  <div class="px-2.5 overflow-hidden text-ellipsis whitespace-nowrap">題材脈絡</div>
                </th>
                <th colspan="1" rowspan="1" class="bg-[#f5f7fa] text-[#909399] font-bold py-3 text-left">
                  <div class="px-2.5 overflow-hidden text-ellipsis whitespace-nowrap">手札題名</div>
                </th>
                <th colspan="1" rowspan="1" class="bg-[#f5f7fa] text-[#909399] font-bold py-3 text-left">
                  <div class="px-2.5 overflow-hidden text-ellipsis whitespace-nowrap">當前章節</div>
                </th>
                <th colspan="1" rowspan="1" class="bg-[#f5f7fa] text-[#909399] font-bold py-3 text-right">
                  <div class="px-2.5 overflow-hidden text-ellipsis whitespace-nowrap">篇幅字數</div>
                </th>
                <th colspan="1" rowspan="1" class="bg-[#f5f7fa] text-[#909399] font-bold py-3 text-right">
                  <div class="px-2.5 overflow-hidden text-ellipsis whitespace-nowrap">感官濃度</div>
                </th>
                <th colspan="1" rowspan="1" class="bg-[#f5f7fa] text-[#909399] font-bold py-3 text-left">
                  <div class="px-2.5 overflow-hidden text-ellipsis whitespace-nowrap">落筆時間</div>
                </th>
              </tr>
            </thead>
          </table>
        </div>
        <div>
          <table cellspacing="0" cellpadding="0" border="0" class="w-full">
            <colgroup>
              <col width="120" />
              <col width="355" />
              <col width="365" />
              <col width="100" />
              <col width="80" />
              <col width="180" />
            </colgroup>
            <tbody>
              {#each novelUpdates as book (book.id)}
                <tr class="hover:bg-[#f5f7fa]">
                  <td rowspan="1" colspan="1" class="py-3 border-b border-[#ebeef5] text-[#606266] text-sm px-2.5 overflow-hidden text-ellipsis whitespace-nowrap">
                    <a
                      title={book.category ?? ''}
                      href={book.categoryTagId != null ? `/library?tag=${book.categoryTagId}` : '/library'}
                      target="_blank"
                      class="text-[#e64d2e] hover:text-[#e64d2e] overflow-hidden text-ellipsis whitespace-nowrap"
                    >
                      {book.category ?? ''}
                    </a>
                  </td>
                  <td rowspan="1" colspan="1" class="px-2.5 overflow-hidden text-ellipsis whitespace-nowrap">
                    <a title={book.title} href="/detail/{book.id}" target="_blank" class="text-[#333] font-bold hover:text-[#e64d2e] overflow-hidden text-ellipsis whitespace-nowrap">{book.title}</a>
                  </td>
                  <td rowspan="1" colspan="1" class="px-2.5 overflow-hidden text-ellipsis whitespace-nowrap">
                    <a
                      href={book.latestChapter?.publicId != null ? `/chapter/${book.id}/${book.latestChapter.publicId}` : '#'}
                      target="_blank"
                      title={book.latestChapter?.title ?? ''}
                      class="overflow-hidden text-ellipsis whitespace-nowrap text-[#606266] hover:text-[#e64d2e]"
                    >
                      {book.latestChapter?.title ?? ''}
                    </a>
                  </td>
                  <td rowspan="1" colspan="1" class="px-2.5 text-right whitespace-nowrap font-din">
                    {formatCount(book.wordCount)}
                  </td>
                  <td rowspan="1" colspan="1" class="px-2.5 text-right whitespace-nowrap font-din">
                    {book.adultRatio > 0 ? `${book.adultRatio}%` : '無'}
                  </td>
                  <td rowspan="1" colspan="1" class="px-2.5 overflow-hidden text-ellipsis whitespace-nowrap font-din">
                    {formatRelativeTime(book.updatedAt)}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </div>
    </div>

    <div class="text-center mt-5">
      <a href="/library" target="_blank" class="hover:text-[#e64d2e] text-[#e64d2e] text-base relative pr-5 after:content-[''] after:absolute after:right-0 after:top-1/2 after:-translate-y-1/2 after:rotate-45 after:w-2 after:h-2 after:border-t-2 after:border-r-2 after:border-[#e64d2e]">
        查看更多
      </a>
    </div>
  </section>
{/if}
