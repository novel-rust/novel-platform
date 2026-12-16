<script lang="ts">
  import Logo from '$lib/components/Logo.svelte';
  import { Input } from '$lib/components/ui/input/index.js';
  import { Button } from '$lib/components/ui/button/index.js';
  import { memberRegister } from '$lib/api';
  import { authStore } from '$lib/stores/authStore';

  const inputClass =
    'h-auto mt-1 px-4 py-3 text-gray-900 bg-white rounded-md shadow-sm placeholder:text-gray-400 focus:border-gray-800 focus-visible:border-gray-800 focus-visible:ring-0';

  let username = $state('');
  let email = $state('');
  let password = $state('');
  let confirmPassword = $state('');
  let error = $state('');
  let loading = $state(false);

  /** 密碼強度規則即時驗譲：大寫、小寫、數字、符號 */
  let passwordRules = $derived({
    uppercase: /[A-Z]/.test(password),
    lowercase: /[a-z]/.test(password),
    digit: /\d/.test(password),
    symbol: /[!@#$%^&*(),.?":{}|<>]/.test(password),
  });

  /** 所有規則皆滿足 */
  let passwordValid = $derived(
    password.length > 0 &&
    passwordRules.uppercase &&
    passwordRules.lowercase &&
    passwordRules.digit &&
    passwordRules.symbol
  );

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    error = '';
    if (password !== confirmPassword) {
      error = '密碼與確認密碼不相符';
      return;
    }
    loading = true;
    try {
      const data = await memberRegister(username, email || null, password);
      await authStore.login(data.token, data.user);
      window.location.href = '/';
    } catch (err: unknown) {
      error = err instanceof Error ? err.message : '註冊失敗，請稍後再試';
    } finally {
      loading = false;
    }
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
        建立您的帳號
      </h1>
      <p class="mt-4 text-gray-600">
        加入我們，開始您的閱讀之旅。
      </p>
    </div>

    <!-- Right Column: Form -->
    <div class="w-full">
      <div class="text-center md:hidden mb-8">
        <Logo class="w-auto h-10 mx-auto" />
      </div>
      <h2 class="text-2xl font-bold text-center text-gray-900">
        會員註冊
      </h2>

      <form class="mt-8 space-y-6" onsubmit={handleSubmit}>
        {#if error}
          <div class="p-3 rounded-md bg-red-50 text-red-700 text-sm">{error}</div>
        {/if}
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
          <label for="email" class="block text-sm font-medium text-gray-700 sr-only">
            電子郵件
          </label>
          <Input
            type="email"
            id="email"
            bind:value={email}
            class={inputClass}
            placeholder="電子郵件地址"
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
        <div class="mt-1 flex flex-col gap-1">
          <div
            class={`flex items-center gap-1.5 text-xs ${passwordRules.uppercase ? 'text-green-600' : 'text-gray-400'}`}
          >
            <span class={passwordRules.uppercase ? 'text-green-500' : 'text-gray-300'}>
              {passwordRules.uppercase ? '✓' : '○'}
            </span>
            <span>包含大寫字母</span>
          </div>
          <div
            class={`flex items-center gap-1.5 text-xs ${passwordRules.lowercase ? 'text-green-600' : 'text-gray-400'}`}
          >
            <span class={passwordRules.lowercase ? 'text-green-500' : 'text-gray-300'}>
              {passwordRules.lowercase ? '✓' : '○'}
            </span>
            <span>包含小寫字母</span>
          </div>
          <div
            class={`flex items-center gap-1.5 text-xs ${passwordRules.digit ? 'text-green-600' : 'text-gray-400'}`}
          >
            <span class={passwordRules.digit ? 'text-green-500' : 'text-gray-300'}>
              {passwordRules.digit ? '✓' : '○'}
            </span>
            <span>包含數字</span>
          </div>
          <div
            class={`flex items-center gap-1.5 text-xs ${passwordRules.symbol ? 'text-green-600' : 'text-gray-400'}`}
          >
            <span class={passwordRules.symbol ? 'text-green-500' : 'text-gray-300'}>
              {passwordRules.symbol ? '✓' : '○'}
            </span>
            <span>包含符號</span>
          </div>
        </div>
        <div>
          <label for="confirm-password" class="block text-sm font-medium text-gray-700 sr-only">
            確認密碼
          </label>
          <Input
            type="password"
            id="confirm-password"
            bind:value={confirmPassword}
            class={inputClass}
            placeholder="確認密碼"
            required
          />
        </div>
        <div>
          <Button
            type="submit"
            disabled={loading || !passwordValid}
            class="h-auto w-full py-3 px-4 rounded-md shadow-sm bg-gray-800 text-white hover:bg-gray-900 focus-visible:ring-2 focus-visible:ring-gray-800"
          >
            {loading ? '註冊中…' : '註冊'}
          </Button>
        </div>
      </form>
      <p class="mt-6 text-sm text-center text-gray-600">
        已經有帳號了？
        <a href="/login" class="font-medium text-gray-600 hover:text-gray-900">
          前往登入
        </a>
      </p>
    </div>
  </div>
</div>
