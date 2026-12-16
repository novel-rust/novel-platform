<script lang="ts">
  import { onMount } from 'svelte';
  import { page } from '$app/state';
  import { getFeaturedTags, getSearchSuggestions } from '$lib/api';
  import { authLoggedIn, authUser, authStore } from '$lib/stores/authStore';
  import type { FeaturedTag } from '$lib/types/api';

  let { navbarStatic = false } = $props();

  const navUnderline =
    "after:absolute after:right-0 after:bottom-[-5px] after:h-[2px] after:w-0 after:bg-primary after:transition-[width] after:duration-300 after:content-[''] hover:after:left-0 hover:after:right-auto hover:after:w-full";

  let tags = $state<FeaturedTag[]>([]);

  async function loadTags() {
    try {
      tags = await getFeaturedTags();
    } catch (error) {
      console.error('Failed to fetch featured tags:', error);
    }
  }

  let searchFormEl;
  let searchInputEl;

  // --- 搜尋推薦詞（每日只向 API 取一次，存 localStorage 當天有效）---
  const SUGGESTION_CACHE_KEY = 'searchSuggestions:v1';
  let suggestions = $state<string[]>([]);
  let showSuggestions = $state(false);
  let searchPlaceholder = $state('無敵天命');

  function cstToday(): string {
    try {
      return new Intl.DateTimeFormat('en-CA', { timeZone: 'Asia/Taipei' }).format(new Date());
    } catch {
      return new Date().toISOString().slice(0, 10);
    }
  }

  function shuffle<T>(items: T[]): T[] {
    const copy = [...items];
    for (let i = copy.length - 1; i > 0; i -= 1) {
      const j = Math.floor(Math.random() * (i + 1));
      [copy[i], copy[j]] = [copy[j], copy[i]];
    }
    return copy;
  }

  function applySuggestions(items: string[]) {
    if (items.length === 0) return;
    suggestions = items;
    searchPlaceholder = items[Math.floor(Math.random() * items.length)] ?? searchPlaceholder;
  }

  async function loadSearchSuggestions() {
    if (typeof window === 'undefined') return;
    try {
      const raw = localStorage.getItem(SUGGESTION_CACHE_KEY);
      if (raw) {
        const cached = JSON.parse(raw) as { date?: string; items?: string[] };
        if (cached.date === cstToday() && Array.isArray(cached.items) && cached.items.length > 0) {
          applySuggestions(cached.items);
          return;
        }
      }
    } catch {
      // 忽略毀損的快取
    }

    try {
      const items = await getSearchSuggestions();
      if (items.length === 0) return;
      const shuffled = shuffle(items);
      localStorage.setItem(
        SUGGESTION_CACHE_KEY,
        JSON.stringify({ date: cstToday(), items: shuffled })
      );
      applySuggestions(shuffled);
    } catch (error) {
      console.error('Failed to fetch search suggestions:', error);
    }
  }

  function chooseSuggestion(term: string) {
    window.location.href = `/search?keyword=${encodeURIComponent(term)}`;
  }

  let isHomePage = $derived(page.url.pathname === '/');
  let showTransparent = $state(true);

  let headerBg = $derived(isHomePage && showTransparent ? 'bg-transparent' : 'bg-white');

  $effect(() => {
    if (typeof window !== 'undefined') {
      if (isHomePage) {
        showTransparent = true;
      }
    }
  });

  async function handleLogout() {
    await authStore.logout();
  }

  onMount(() => {
    authStore.init();
    loadTags();
    void loadSearchSuggestions();

    function handleScroll() {
      if (isHomePage) {
        showTransparent = window.scrollY <= 10;
      }
    }

    window.addEventListener('scroll', handleScroll);
    handleScroll();

    return () => {
      window.removeEventListener('scroll', handleScroll);
    };
  });
</script>

<header
  class="fixed top-0 left-0 z-[1000] w-full transition-colors duration-300 ease-in-out {headerBg}"
>
  <div class="mx-auto flex h-[72px] max-w-[1200px] items-center justify-between">
    <div class="flex flex-grow items-center">
      <div class="h-[49px] w-[164px] shrink-0">
        <a href="/" aria-label="Novel.Rust" class="block h-[49px] w-[164px] bg-[url(/logo.svg)] bg-contain bg-center bg-no-repeat"></a>
      </div>
      <nav class="ml-8 flex flex-nowrap items-center">
        <a href="/" class="relative mr-6 cursor-pointer whitespace-nowrap text-sm font-medium text-text-main no-underline {navUnderline}">今日手札</a>
        <div class="group relative mr-6 flex cursor-pointer whitespace-nowrap text-sm font-medium text-text-main no-underline {navUnderline}">
          <a href="/library" class="flex items-center"><span>藏書閣</span></a>
          <div class="absolute left-1/2 top-[19px] z-10 hidden -translate-x-1/2 pt-[31px] group-hover:block group-hover:animate-[header_anime_fadeIn_.3s_ease-in-out_both]">
            <div class="flex w-[285px] flex-wrap justify-start rounded-xl bg-white p-[12px_0_12px_22px] shadow-[0_0_4px_4px_rgba(146,146,146,.05)]">
              {#if tags && tags.length > 0}
                {#each tags.slice(0, 12) as tag}
                  <a href={`/library?tag=${tag.id}`} class="m-[2px_6px] flex h-[34px] w-[68px] items-center justify-center rounded text-sm leading-[22px] text-text-main no-underline hover:bg-[rgba(230,0,0,.05)] hover:text-primary">{tag.name}</a>
                {/each}
              {:else}
                <div class="text-sm text-gray-500 p-2">載入中...</div>
              {/if}
            </div>
          </div>
        </div>
        <a href="/rank" class="relative mr-6 cursor-pointer whitespace-nowrap text-sm font-medium text-text-main no-underline {navUnderline}">私藏熱榜</a>
        <a href="/library?status=completed" class="relative mr-6 cursor-pointer whitespace-nowrap text-sm font-medium text-text-main no-underline {navUnderline}">終章全本</a>
        <a href="/library?classic=1" class="relative mr-6 cursor-pointer whitespace-nowrap text-sm font-medium text-text-main no-underline {navUnderline}">經典精選</a>
      </nav>
      <form bind:this={searchFormEl} id="search-form" class="relative ml-6 flex-grow" method="get" action="/search">
        <div class="flex h-10 min-w-[220px] max-w-[398px] flex-grow items-center justify-between rounded-full bg-[#f6f8fa] px-4">
          <input bind:this={searchInputEl} id="search-input" class="h-10 flex-grow border-0 bg-transparent text-sm leading-[30px] outline-none" name="keyword" type="text" placeholder={searchPlaceholder} autocomplete="off" onfocus={() => (showSuggestions = true)} onblur={() => setTimeout(() => (showSuggestions = false), 150)} />
          <button aria-label="搜尋" class="h-5 w-5 cursor-pointer overflow-hidden border-0 bg-transparent text-primary text-lg icon-detail outline-none" type="submit"><span class="sr-only">搜尋</span></button>
        </div>
        {#if showSuggestions && suggestions.length > 0}
          <div class="absolute left-0 top-[44px] z-30 w-full max-w-[398px] overflow-hidden rounded-xl border border-gray-100 bg-white shadow-[0_4px_16px_rgba(0,0,0,0.08)]">
            <div class="px-4 pb-1 pt-3 text-xs text-gray-400">熱門搜尋</div>
            <ul class="pb-2">
              {#each suggestions as term}
                <li>
                  <button
                    type="button"
                    class="flex w-full items-center gap-2 px-4 py-2 text-left text-sm text-text-main transition-colors hover:bg-[#f6f8fa] hover:text-primary"
                    onmousedown={(event) => {
                      event.preventDefault();
                      chooseSuggestion(term);
                    }}
                  >
                    <span class="icon-search text-xs text-gray-400"></span>
                    <span class="truncate">{term}</span>
                  </button>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </form>
    </div>

    <div class="ml-7 flex items-center">
      <a href="/messages" class="group flex h-12 w-12 flex-col items-center justify-center text-xs font-normal text-[#333] cursor-pointer relative no-underline">
        <i class="icon-message text-[20px] leading-none group-hover:animate-[yomp_.3s]"></i>
        <span>信箋</span>
      </a>
      <a href="/history" class="group flex h-12 w-12 flex-col items-center justify-center text-xs font-normal text-[#333] cursor-pointer relative no-underline">
        <i class="icon-history text-[20px] leading-none group-hover:animate-[yomp_.3s]"></i>
        <span>足跡</span>
      </a>
      <a href="/bookshelf" class="group flex h-12 w-12 flex-col items-center justify-center text-xs font-normal text-[#333] cursor-pointer relative no-underline">
        <i class="icon-bookshelf text-[20px] leading-none group-hover:animate-[yomp_.3s]"></i>
        <span>書匣</span>
      </a>
      <a href="/recommendations" class="ml-5 flex h-10 w-[102px] items-center justify-center rounded-lg bg-[#fff] text-sm text-text-main no-underline hover:bg-[#fef2f2]">
        <i class="icon-recommendations text-[20px] leading-none mr-[3px] text-[#ff0000]"></i>
        私房薦書
      </a>
      {#if $authLoggedIn}
        <div class="group relative ml-[22px] h-[34px] w-[34px] cursor-pointer">
          <a href="/profile">
            <img
              src={$authUser?.avatar ?? '/avatar/avatar_1.avif'}
              alt="用戶頭像"
              class="h-[34px] w-[34px] rounded-full"
              onerror={(event) => { const target = event.target as HTMLImageElement; target.src = '/avatar/avatar_1.avif'; }}
            />
          </a>
          <div class="absolute left-1/2 top-[34px] z-10 hidden -translate-x-1/2 animate-[header_anime_fadeIn_.3s_ease-in-out_both] pt-[6px] group-hover:block">
            <div class="mt-[10px] w-52 rounded-xl bg-white p-3 shadow-[0_0_4px_4px_rgba(146,146,146,.05)]">
              <div class="mb-2 text-center text-base font-medium text-text-main">{$authUser?.username ?? '用戶'}</div>
              <div class="my-2 h-px bg-slate-100"></div>
              <a href="/profile" class="flex h-[38px] w-full items-center justify-center rounded-lg px-[10px] text-text-main no-underline hover:bg-[#f6f8fa]">個人資料</a>
              <div class="my-2 h-px bg-slate-100"></div>
              <button type="button" onclick={handleLogout} class="flex h-[38px] w-full items-center justify-center rounded-lg px-[10px] text-text-main no-underline hover:bg-[#f6f8fa]">登出帳號</button>
            </div>
          </div>
        </div>
      {:else}
        <a href="/login" class="ml-[18px] flex cursor-pointer items-center justify-center text-base font-medium text-text-main">登入</a>
      {/if}
    </div>
  </div>
</header>
