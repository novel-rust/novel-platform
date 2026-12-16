<script lang="ts">
  import { getAuthToken, submitRecommendation } from '$lib/api';
  import { Input } from '$lib/components/ui/input/index.js';
  import { Textarea } from '$lib/components/ui/textarea/index.js';
  import { Button } from '$lib/components/ui/button/index.js';

  const fieldClass =
    'h-auto mt-1 py-2.5 px-3 rounded-md border-gray-300 text-gray-900 placeholder:text-gray-400 focus:border-primary focus-visible:border-primary focus-visible:ring-0';

  let title = $state('');
  let author = $state('');
  let description = $state('');
  let sourceUrl = $state('');

  let submissionStatus = $state<'idle' | 'submitting' | 'success' | 'error'>('idle');
  let message = $state('');

  const isLoggedIn = $derived(!!getAuthToken());

  async function handleSubmit() {
    if (!title || !author || !description || !sourceUrl) {
      submissionStatus = 'error';
      message = '所有欄位均為必填。';
      return;
    }

    submissionStatus = 'submitting';
    message = '';

    try {
      await submitRecommendation({ title, author, description, sourceUrl });
      submissionStatus = 'success';
      message = '感謝您的推薦！我們會盡快審核。';
      title = '';
      author = '';
      description = '';
      sourceUrl = '';
    } catch (error: unknown) {
      submissionStatus = 'error';
      message = error instanceof Error ? error.message : '提交失敗，請稍後再試。';
    }
  }
</script>

<div class="w-full max-w-2xl mx-auto bg-white rounded-xl shadow-lg p-8 md:p-12">
  <h2 class="text-3xl font-bold text-center text-gray-800 mb-2">推薦好書</h2>
  <p class="text-center text-gray-500 mb-10">分享您喜愛的書籍，讓更多人發現精彩的作品。</p>

  {#if !isLoggedIn}
    <div class="text-center p-8 rounded-lg bg-gray-50 border border-gray-200">
      <p class="text-gray-600 mb-4">推薦好書需要先登入會員。</p>
      <a
        href="/login"
        class="inline-flex items-center justify-center rounded-md bg-primary px-6 py-2.5 text-sm font-medium text-white hover:bg-red-700"
      >
        前往登入
      </a>
    </div>
  {:else if submissionStatus === 'success'}
    <div class="text-center p-6 bg-green-50 border border-green-200 rounded-lg">
      <p class="font-semibold text-green-700">{message}</p>
      <Button onclick={() => (submissionStatus = 'idle')} class="h-auto mt-4 px-4 py-2 text-sm font-medium text-white bg-primary rounded-md hover:bg-red-700">
        繼續推薦
      </Button>
    </div>
  {:else}
    <form onsubmit={(e) => { e.preventDefault(); handleSubmit(); }} class="space-y-6">
      <div>
        <label for="title" class="block text-sm font-medium text-gray-700 mb-1">書籍名稱</label>
        <Input type="text" id="title" bind:value={title} required class={fieldClass} />
      </div>
      <div>
        <label for="author" class="block text-sm font-medium text-gray-700 mb-1">作者</label>
        <Input type="text" id="author" bind:value={author} required class={fieldClass} />
      </div>
      <div>
        <label for="description" class="block text-sm font-medium text-gray-700 mb-1">簡介</label>
        <Textarea id="description" bind:value={description} rows={4} required class="h-auto mt-1 min-h-0 py-2.5 px-3 rounded-md border-gray-300 text-gray-900 placeholder:text-gray-400 focus:border-primary focus-visible:border-primary focus-visible:ring-0"></Textarea>
      </div>
      <div>
        <label for="sourceUrl" class="block text-sm font-medium text-gray-700 mb-1">來源地址</label>
        <Input type="url" id="sourceUrl" bind:value={sourceUrl} required placeholder="https://example.com/book/123" class={fieldClass} />
      </div>

      {#if submissionStatus === 'error'}
        <div class="text-center p-3 bg-red-50 border border-red-200 rounded-lg">
          <p class="text-sm font-medium text-red-700">{message}</p>
        </div>
      {/if}

      <div class="pt-4">
        <Button type="submit" disabled={submissionStatus === 'submitting'} class="h-auto w-full py-3 px-4 rounded-md shadow-sm text-base font-medium text-white bg-primary hover:bg-red-700 focus-visible:ring-2 focus-visible:ring-primary disabled:bg-gray-400 disabled:opacity-100">
          {submissionStatus === 'submitting' ? '提交中...' : '提交推薦'}
        </Button>
        <p class="mt-2 text-center text-xs text-gray-400">每位會員每日最多推薦 5 次</p>
      </div>
    </form>
  {/if}
</div>
