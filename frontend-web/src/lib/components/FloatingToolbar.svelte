<script lang="ts">
  import { catalogueModalStore } from '$lib/stores/catalogueModalStore';
  import { settingsModalStore } from '$lib/stores/toggleStore';
  import { reportModalStore } from '$lib/stores/toggleStore';
  import { qrCodeModalStore } from '$lib/stores/toggleStore';
  import { privacyModeStore } from '$lib/stores/toggleStore';

  let { bookId = undefined }: { bookId?: string } = $props();

  function parseBookIdFromPath() {
    // 支持 /chapter/:bookId/:chapterId
    const match = window.location.pathname.match(/\/chapter\/([^/]+)\//);
    if (match) {
      return match[1];
    }
    return undefined;
  }

  if (!bookId && typeof window !== 'undefined') {
    bookId = parseBookIdFromPath();
  }

  const buttons = [
    { id: 'catalogue', icon: 'icon-catalogue', text: '目錄' },
    { id: 'settings', icon: 'icon-settings', text: '設定' },
    { id: 'privacy', text: '隱私' },
    { id: 'qrcode', icon: 'icon-qrcode', text: '掃碼閱讀' },
    { id: 'report', icon: 'icon-report', text: '回報錯誤' },
    { id: 'top', icon: 'icon-top', text: '頂部' },
  ];

  function handleButtonClick(buttonId: string) {
    if (buttonId === 'top') {
      window.scrollTo({ top: 0, behavior: 'auto' });
    } else if (buttonId === 'catalogue') {
      catalogueModalStore.open(bookId ?? '');
    } else if (buttonId === 'settings') {
      settingsModalStore.set(true);
    } else if (buttonId === 'qrcode') {
      qrCodeModalStore.set(true);
    } else if (buttonId === 'report') {
      reportModalStore.set(true);
    } else if (buttonId === 'privacy') {
      privacyModeStore.toggle();
    } else {
      console.log(`${buttonId} clicked`);
    }
  }
</script>

<div
  class="fixed top-[310px] flex flex-col gap-[5px] z-[1000] transition-[right] duration-300"
  style="right: calc((100% - var(--reader-page-width)) / 2 - 20px - 60px);"
>
  {#each buttons as button}
    <button
      class="w-[60px] h-[60px] flex flex-col items-center justify-center border-0 rounded-lg cursor-pointer transition-all duration-200 ease-in-out py-2 text-xs shadow-[0_1px_3px_rgba(0,0,0,0.1)] hover:opacity-80"
      onclick={() => handleButtonClick(button.id)}
      aria-pressed={button.id === 'privacy' ? $privacyModeStore : undefined}
      title={button.id === 'privacy'
        ? ($privacyModeStore ? '關閉隱私模式（恢復清晰）' : '開啟隱私模式（模糊正文）')
        : undefined}
      style="background-color: var(--reader-bg-main); color: {button.id === 'privacy' && $privacyModeStore ? '#e60000' : 'var(--reader-text)'};"
    >
      {#if button.id === 'privacy'}
        <svg
          xmlns="http://www.w3.org/2000/svg"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          stroke-linejoin="round"
          class="h-5 w-5 mb-1"
          aria-hidden="true"
        >
          <path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z" />
          <circle cx="12" cy="12" r="3" />
        </svg>
      {:else}
        <i class="icon {button.icon} text-xl mb-1"></i>
      {/if}
      <span>{button.text}</span>
    </button>
  {/each}
</div>
