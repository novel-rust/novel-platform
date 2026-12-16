<script lang="ts">
  import { onMount } from 'svelte';
  import { getReaderSiteConfig } from '$lib/api';

  /**
   * 內容分級（18+）年齡確認提示。
   *
   * 後台啟用 `content_rating_enabled` 後，每位訪客在每個瀏覽器工作階段
   * 首次開啟本站時都需確認已成年；確認結果同時寫入 sessionStorage 與
   * 不設期限的 session cookie（分頁共用），關閉瀏覽器後自動清除，
   * 下次開啟會再次詢問。
   */
  const CONFIRMED_KEY = 'contentRatingAdultConfirmed';
  const CONFIRMED_COOKIE = 'content_rating_confirmed=1';

  let dialogEl = $state<HTMLDialogElement | null>(null);
  let enabled = $state(false);
  let declined = $state(false);
  let confirmed = $state(false);

  function isAlreadyConfirmed(): boolean {
    try {
      if (sessionStorage.getItem(CONFIRMED_KEY) === '1') return true;
    } catch {
      // sessionStorage 不可用（例如部分無痕模式）時改看 cookie
    }
    return document.cookie
      .split('; ')
      .some((entry) => entry === CONFIRMED_COOKIE);
  }

  function rememberConfirmation() {
    try {
      sessionStorage.setItem(CONFIRMED_KEY, '1');
    } catch {
      // 忽略：cookie 仍可跨分頁記住本次工作階段
    }
    // 不設 Expires／Max-Age → session cookie，關閉瀏覽器即失效
    document.cookie = `${CONFIRMED_COOKIE}; path=/; SameSite=Lax`;
  }

  onMount(() => {
    if (isAlreadyConfirmed()) return;

    getReaderSiteConfig()
      .then((config) => {
        if (!config.contentRatingEnabled) return;
        enabled = true;
        dialogEl?.showModal();
      })
      .catch((error) => {
        // 設定讀取失敗時不阻擋閱讀，避免後端異常造成全站無法使用
        console.error('Failed to load reader site config:', error);
      });
  });

  function confirmAdult() {
    confirmed = true;
    rememberConfirmation();
    dialogEl?.close();
  }

  function declineAdult() {
    declined = true;
  }

  function handleCancel(event: Event) {
    // 未確認前不允許以 Esc 關閉提示
    event.preventDefault();
  }

  function handleClose() {
    // 若被瀏覽器或其他方式關閉而尚未確認，立即重新開啟
    if (!confirmed && enabled) {
      dialogEl?.showModal();
    }
  }

  function leaveSite() {
    window.location.replace('about:blank');
  }
</script>

<dialog
  bind:this={dialogEl}
  oncancel={handleCancel}
  onclose={handleClose}
  aria-labelledby="content-rating-title"
  aria-describedby="content-rating-description"
  class="m-auto w-[min(92vw,30rem)] rounded-2xl bg-white p-0 text-gray-800 shadow-2xl backdrop:bg-black/60"
>
  <div class="p-6 sm:p-8">
    {#if declined}
      <h2 id="content-rating-title" class="mb-4 text-center text-2xl font-semibold text-gray-800">
        無法進入本站
      </h2>
      <p id="content-rating-description" class="mb-6 text-center leading-relaxed text-gray-600">
        很抱歉，本站目前啟用了內容分級保護模式，僅限年滿 18 歲（或您所在地區法定成年年齡）之使用者瀏覽。
      </p>
      <button
        type="button"
        onclick={leaveSite}
        class="w-full rounded-md bg-gray-700 px-4 py-3 font-semibold text-white transition-colors hover:bg-gray-800"
      >
        離開本站
      </button>
    {:else}
      <div class="mb-4 flex justify-center">
        <span
          class="inline-flex h-14 w-14 items-center justify-center rounded-full bg-red-50 text-xl font-bold text-red-600"
          aria-hidden="true">18+</span
        >
      </div>
      <h2 id="content-rating-title" class="mb-3 text-center text-2xl font-semibold text-gray-800">
        內容分級提示
      </h2>
      <p id="content-rating-description" class="mb-6 text-center leading-relaxed text-gray-600">
        本站已啟用內容分級保護，部分作品僅適合年滿 18 歲（或您所在地區法定成年年齡）之讀者瀏覽。<br />
        請確認您已符合年齡要求。
      </p>
      <div class="flex flex-col gap-3 sm:flex-row">
        <button
          type="button"
          onclick={confirmAdult}
          class="flex-1 rounded-md bg-[#3b82f6] px-4 py-3 font-semibold text-white transition-colors hover:bg-[#2563eb]"
        >
          我已滿 18 歲
        </button>
        <button
          type="button"
          onclick={declineAdult}
          class="flex-1 rounded-md border border-gray-300 bg-white px-4 py-3 font-semibold text-gray-700 transition-colors hover:bg-gray-50"
        >
          我未滿 18 歲
        </button>
      </div>
    {/if}
  </div>
</dialog>
