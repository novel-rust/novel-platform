<script lang="ts">
  import Logo from '$lib/components/Logo.svelte';
  import { Input } from '$lib/components/ui/input/index.js';
  import { Button } from '$lib/components/ui/button/index.js';
  import { memberLogin, saveAuthToken } from '$lib/api';
  import { authStore } from '$lib/stores/authStore';

  const inputClass =
    'h-auto mt-1 px-4 py-3 text-gray-900 bg-white rounded-md shadow-sm placeholder:text-gray-400 focus:border-gray-800 focus-visible:border-gray-800 focus-visible:ring-0';

  let username = $state('');
  let password = $state('');
  let error = $state('');
  let loading = $state(false);

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    error = '';
    loading = true;
    try {
      const data = await memberLogin(username, password);
      await authStore.login(data.token, data.user);
      window.location.href = '/';
    } catch (err: unknown) {
      error = err instanceof Error ? err.message : '登入失敗，請稍後再試';
    } finally {
      loading = false;
    }
  }

  function handleSocialLogin(provider: 'google' | 'x') {
    console.log(`Logging in with ${provider}`);
  }
</script>

<div class="flex items-center justify-center min-h-screen bg-gray-50">
  <div class="w-full max-w-4xl p-8 mx-4 bg-white rounded-2xl shadow-lg md:grid md:grid-cols-2 md:gap-16 md:p-12">
    <!-- Left Column: Branding -->
    <div class="flex-col justify-center hidden md:flex">
      <div class="mb-8">
        <Logo class="w-auto h-12" />
      </div>
      <h1 class="text-3xl font-bold tracking-tight text-gray-900">
        歡迎回來
      </h1>
      <p class="mt-4 text-gray-600">
        登入以繼續探索精彩的小說世界。
      </p>
    </div>

    <!-- Right Column: Form -->
    <div class="w-full">
      <div class="text-center md:hidden mb-8">
        <Logo class="w-auto h-10 mx-auto" />
      </div>
      <h2 class="text-2xl font-bold text-center text-gray-900">
        會員登入
      </h2>

      <div class="mt-8 space-y-4">
        <!-- Social Logins -->
        <Button
          type="button"
          variant="outline"
          onclick={() => handleSocialLogin('google')}
          disabled
          class="h-auto w-full py-2.5 px-4 rounded-md shadow-sm bg-white text-gray-700 border-gray-300 hover:bg-gray-50 opacity-50 cursor-not-allowed"
        >
          <img class="w-5 h-5 mr-2" src="https://www.svgrepo.com/show/475656/google-color.svg" alt="Google logo">
          使用 Google 帳號繼續
        </Button>
        <Button
          type="button"
          variant="outline"
          onclick={() => handleSocialLogin('x')}
          disabled
          class="h-auto w-full py-2.5 px-4 rounded-md shadow-sm bg-white text-gray-700 border-gray-300 hover:bg-gray-50 opacity-50 cursor-not-allowed"
        >
          <svg class="w-5 h-5 mr-2" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg">
            <path d="M18.901 1.153H22.64L14.773 10.131L23.845 22.847H16.318L10.816 15.827L4.455 22.847H0.71L9.03 13.313L0 1.153H7.745L12.833 7.631L18.901 1.153ZM17.61 20.644H19.64L6.46 3.24H4.29L17.61 20.644Z" fill="currentColor"/>
          </svg>
          使用 X 帳號繼續
        </Button>

        <!-- Divider -->
        <div class="relative flex items-center py-4">
          <div class="flex-grow border-t border-gray-200"></div>
          <span class="flex-shrink mx-4 text-xs text-gray-400">或使用電子郵件</span>
          <div class="flex-grow border-t border-gray-200"></div>
        </div>

        <!-- Username/Password Form -->
        {#if error}
          <div class="p-3 rounded-md bg-red-50 text-red-700 text-sm">{error}</div>
        {/if}
        <form class="space-y-6" onsubmit={handleSubmit}>
          <div>
            <label for="username" class="block text-sm font-medium text-gray-700 sr-only">
              使用者名稱
            </label>
            <Input
              type="text"
              id="username"
              bind:value={username}
              class={inputClass}
              placeholder="使用者名稱"
              required
            />
          </div>
          <div>
            <label for="password" class="block text-sm font-medium text-gray-700 sr-only">
              密碼
            </label>
            <Input
              type="password"
              id="password"
              bind:value={password}
              class={inputClass}
              placeholder="密碼"
              required
            />
          </div>
          <div class="flex items-center justify-end text-sm">
            <a href="/forgot-password" class="font-medium text-gray-600 hover:text-gray-900">
              忘記密碼？
            </a>
          </div>
          <div>
            <Button
              type="submit"
              disabled={loading}
              class="h-auto w-full py-3 px-4 rounded-md shadow-sm bg-gray-800 text-white hover:bg-gray-900 focus-visible:ring-2 focus-visible:ring-gray-800"
            >
              {loading ? '登入中…' : '登入'}
            </Button>
          </div>
        </form>
        <p class="mt-6 text-sm text-center text-gray-600">
          還沒有帳號？
          <a href="/signup" class="font-medium text-gray-600 hover:text-gray-900">
            立即註冊
          </a>
        </p>
      </div>
    </div>
  </div>
</div>
