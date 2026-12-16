<script lang="ts">
  import { reportModalStore } from '$lib/stores/toggleStore';
  import { submitErrorReport } from '$lib/api';
  import { Dialog, DialogContent } from '$lib/components/ui/dialog/index.js';
  import { Textarea } from '$lib/components/ui/textarea/index.js';
  import { Button } from '$lib/components/ui/button/index.js';

  let isOpen = $state(false);
  let reason = $state('');
  let isVerifying = $state(false);
  let isVerified = $state(false);
  let submissionStatus = $state<'idle' | 'submitting' | 'success' | 'error'>('idle');
  let errorMessage = $state('');

  $effect(() => {
    const unsubscribe = reportModalStore.subscribe((value) => {
      isOpen = value;
      if (!value) {
        // Reset state when closed
        reason = '';
        isVerifying = false;
        isVerified = false;
        submissionStatus = 'idle';
        errorMessage = '';
      }
    });
    return unsubscribe;
  });

  function handleVerify() {
    isVerifying = true;
    // 簡易人機驗證（僅前端互動，後端不驗證）
    setTimeout(() => {
      isVerifying = false;
      isVerified = true;
    }, 1000);
  }

  async function handleSubmit() {
    if (!reason.trim() || !isVerified) return;

    const match = window.location.pathname.match(/^\/chapter\/([^/]+)\/([^/]+)/);
    if (!match) {
      submissionStatus = 'error';
      errorMessage = '找不到章節資訊，請重新整理後再試。';
      return;
    }

    submissionStatus = 'submitting';
    errorMessage = '';
    try {
      await submitErrorReport({
        bookId: match[1],
        chapterId: match[2],
        reason: reason.trim(),
      });
      submissionStatus = 'success';
      setTimeout(() => {
        reportModalStore.set(false);
      }, 2000);
    } catch (error) {
      submissionStatus = 'error';
      errorMessage = error instanceof Error ? error.message : '回報失敗，請稍後再試。';
    }
  }
</script>

<Dialog bind:open={isOpen} onOpenChange={(v) => reportModalStore.set(v)}>
  <DialogContent
    showCloseButton={false}
    class="w-[500px] sm:max-w-[500px] max-w-[90%] rounded-xl p-8 text-base data-open:animate-none data-closed:animate-none"
  >
    <h3 id="modal-title" class="text-2xl font-semibold text-center mb-6">問題回報</h3>

    {#if submissionStatus === 'success'}
      <div class="text-center py-8">
        <p>感謝您的回報！</p>
        <p>我們已收到您的訊息，將盡快處理。</p>
      </div>
    {:else}
      <form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }}>
        <div class="mb-6">
          <label for="reason" class="block mb-2 text-gray-700">請填寫錯誤原因</label>
          <Textarea id="reason" bind:value={reason} rows={5} placeholder="請詳細描述您遇到的問題，例如：錯字、段落不對、圖片無法顯示等..." class="p-3 min-h-0"></Textarea>
          <p class="mt-1 text-xs text-gray-400">會員每日最多 5 次，訪客每日最多 1 次。</p>
        </div>

        <div class="mb-6">
          <div class="block mb-2 text-gray-700">人機驗證</div>
          <div class="border border-gray-300 rounded-md p-4 flex justify-center items-center">
            {#if !isVerified}
              <Button type="button" onclick={handleVerify} disabled={isVerifying} class="h-auto bg-[#3b82f6] text-white px-4 py-2 rounded-md hover:bg-[#3b82f6] disabled:opacity-100">
                {#if isVerifying}
                  <span class="inline-block h-[1em] w-[1em] border-2 border-transparent border-t-white rounded-full animate-[report-spin_1s_linear_infinite]"></span> 驗證中...
                {:else}
                  點擊進行驗證
                {/if}
              </Button>
            {:else}
              <div class="text-green-600 font-semibold flex items-center">
                <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="currentColor" class="w-5 h-5 mr-2"><path fill-rule="evenodd" d="M10 18a8 8 0 100-16 8 8 0 000 16zm3.707-9.293a1 1 0 00-1.414-1.414L9 10.586 7.707 9.293a1 1 0 00-1.414 1.414l2 2a1 1 0 001.414 0l4-4z" clip-rule="evenodd" /></svg>
                驗證成功
              </div>
            {/if}
          </div>
        </div>

        <Button type="submit" disabled={!reason || !isVerified || submissionStatus === 'submitting'} class="h-auto w-full bg-[#ef4444] text-white p-3 rounded-md text-base font-semibold hover:bg-[#ef4444] disabled:bg-[#9ca3af] disabled:opacity-100">
          {#if submissionStatus === 'submitting'}
            提交中...
          {:else}
            提交
          {/if}
        </Button>
        {#if submissionStatus === 'error' && errorMessage}
          <p class="mt-3 text-center text-sm text-red-600">{errorMessage}</p>
        {/if}
      </form>
    {/if}
  </DialogContent>
</Dialog>
