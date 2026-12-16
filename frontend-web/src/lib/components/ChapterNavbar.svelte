<script lang="ts">
  import { onMount } from 'svelte';
  import Logo from './Logo.svelte';
  import { authLoggedIn, authUser, authStore } from '$lib/stores/authStore';

  let loggedIn = $authLoggedIn;

  async function handleLogout() {
    await authStore.logout();
  }

  onMount(() => {
    authStore.init();
  });
</script>

<header class="bg-transparent">
  <div class="flex h-[72px] items-center justify-between max-w-[1200px] mx-auto px-[72px]">
    <!-- Left Section: Logo -->
    <Logo />

    <!-- Right Section: User Actions -->
    <div class="flex items-center" style="color: var(--reader-text);">
      <a href="/history" class="group flex h-12 w-12 flex-col items-center justify-center text-xs font-normal cursor-pointer relative no-underline transition-colors">
        <i class="icon-history text-[20px] leading-none group-hover:animate-[yomp_.3s]"></i>
        <span>足跡</span>
      </a>
      <a href="/bookshelf" class="group flex h-12 w-12 flex-col items-center justify-center text-xs font-normal cursor-pointer relative no-underline transition-colors">
        <i class="icon-bookshelf text-[20px] leading-none group-hover:animate-[yomp_.3s]"></i>
        <span>書架</span>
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
