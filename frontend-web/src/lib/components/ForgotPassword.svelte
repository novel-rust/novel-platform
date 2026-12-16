<script lang="ts">
  import Logo from '$lib/components/Logo.svelte';
  import { Input } from '$lib/components/ui/input/index.js';
  import { Button } from '$lib/components/ui/button/index.js';
  import { memberForgotPassword } from '$lib/api';

  const inputClass =
    'h-auto mt-1 px-4 py-3 text-gray-900 bg-white rounded-md shadow-sm placeholder:text-gray-400 focus:border-gray-800 focus-visible:border-gray-800 focus-visible:ring-0';

  let email = $state('');
  let error = $state('');
  let success = $state(false);
  let loading = $state(false);

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    error = '';
    success = false;
    loading = true;
    try {
      await memberForgotPassword(email);
      success = true;
    } catch (err: unknown) {
      error = err instanceof Error ? err.message : '發送失敗，請稍後再試';
    } finally {
      loading = false;
    }
  }
</script>

<div class="flex items-center justify-center min-h-screen bg-gray-50">
  <div class="w-full max-w-md p-8 mx-4 space-y-8 bg-white rounded-2xl shadow-lg sm:p-12">
    <div class="text-center">
        <Logo class="w-auto h-10 mx-auto" />
        <h2 class="mt-6 text-2xl font-bold text-center text-gray-900">
            忘記密碼？
        </h2>
        <p class="mt-2 text-sm text-gray-600">
            別擔心，我們將會寄送重設密碼的說明給您。
        </p>
    </div>
    <form class="mt-8 space-y-6" onsubmit={handleSubmit}>
      {#if error}
        <div class="p-3 rounded-md bg-red-50 text-red-700 text-sm">{error}</div>
      {/if}
      {#if success}
        <div class="p-3 rounded-md bg-green-50 text-green-700 text-sm">
          如果該電子郵件存在於我們的系統中，您將會收到一封密碼重設說明。
        </div>
      {/if}
      <div>
        <label for="email" class="block text-sm font-medium text-gray-700 sr-only">
          電子郵件
        </label>
        <Input
          type="email"
          id="email"
          bind:value={email}
          class={inputClass}
          placeholder="請輸入您的電子郵件地址"
          required
        />
      </div>
      <div>
        <Button
          type="submit"
          disabled={loading}
          class="h-auto w-full py-3 px-4 rounded-md shadow-sm bg-gray-800 text-white hover:bg-gray-900 focus-visible:ring-2 focus-visible:ring-gray-800"
        >
          {loading ? '發送中…' : '發送重設連結'}
        </Button>
      </div>
    </form>
    <div class="text-sm text-center">
        <a href="/login" class="font-medium text-gray-600 hover:text-gray-900">
            返回登入
        </a>
    </div>
  </div>
</div>
