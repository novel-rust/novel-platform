<script lang="ts">
  import {
    forceMaskedAdultBooks,
    globalAdultCoversEnabled,
    maskAdultCover,
    revealAdultCover,
    revealedAdultBooks
  } from '$lib/stores/adultRevealStore';

  interface Props {
    /** 書籍 public_id（相容舊資料的數字 id） */
    id: string | number;
    title: string;
    cover?: string | null;
    /** 後台標記的 18+ 內容旗標 */
    isAdult?: boolean;
    /** 外層尺寸／圓角樣式（例如 h-full w-full、w-24 h-32） */
    class?: string;
    /** 圖片額外樣式（例如 shadow-lg） */
    imgClass?: string;
  }

  let {
    id,
    title,
    cover = null,
    isAdult = false,
    class: className = 'h-full w-full',
    imgClass = ''
  }: Props = $props();

  const src = $derived(cover || '/no_cover.avif');
  // 統一轉字串，避免舊 API 數字 id 與 localStorage 字串 id 不一致
  const bookKey = $derived(String(id));
  // 會員在用戶中心設定「全部顯示」時直接放行（本地同步初始化，避免刷新時遮罩閃現）
  const globallyEnabled = $derived($globalAdultCoversEnabled);
  const revealed = $derived($revealedAdultBooks.has(bookKey));
  const forceMasked = $derived($forceMaskedAdultBooks.has(bookKey));
  const masked = $derived(
    isAdult && (forceMasked || (!globallyEnabled && !revealed))
  );

  function handleReveal(event: MouseEvent) {
    // 封面常包在 <a> 內，避免點擊揭開時同時跳轉
    event.preventDefault();
    event.stopPropagation();
    revealAdultCover(bookKey);
  }

  function handleMask(event: MouseEvent) {
    event.preventDefault();
    event.stopPropagation();
    maskAdultCover(bookKey);
  }

  function handleImageError(event: Event) {
    const img = event.target as HTMLImageElement;
    img.src = '/no_cover.avif';
    img.onerror = null;
  }
</script>

<div class="relative overflow-hidden {className}">
  {#if masked}
    <button
      type="button"
      onclick={handleReveal}
      title="點擊顯示 18+ 封面"
      aria-label={`顯示《${title}》的 18+ 封面`}
      class="absolute inset-0 flex h-full w-full cursor-pointer flex-col items-center justify-center gap-1 bg-gradient-to-br from-neutral-700 via-neutral-900 to-black px-1 text-center text-white"
    >
      <span
        class="rounded border border-white/70 px-1.5 py-0.5 text-xs font-bold tracking-widest"
        >18+</span
      >
      <span class="text-[10px] leading-tight text-white/75">點擊顯示</span>
    </button>
  {:else}
    <img
      {src}
      alt={title}
      class="block h-full w-full object-cover {imgClass}"
      onerror={handleImageError}
    />
    {#if isAdult}
      <button
        type="button"
        onclick={handleMask}
        title="重新遮罩 18+ 封面"
        aria-label={`重新遮罩《${title}》的 18+ 封面`}
        class="absolute left-1 top-1 z-10 flex h-5 w-5 cursor-pointer items-center justify-center rounded-full bg-black/60 text-white transition-colors hover:bg-black/85 focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-white"
      >
        <svg
          xmlns="http://www.w3.org/2000/svg"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
          class="h-3 w-3"
          aria-hidden="true"
        >
          <path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z" />
          <circle cx="12" cy="12" r="3" />
        </svg>
      </button>
    {/if}
  {/if}
</div>
