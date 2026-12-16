<script lang="ts">
  import { onMount } from 'svelte';
  import { memberChangePassword, memberUpdateAdultCoverPreference, memberUploadAvatarUrl, memberUpdateProfile } from '$lib/api';
  import { clearForceMaskedAdultCovers, setGlobalAdultCoversEnabled } from '$lib/stores/adultRevealStore';
  import { Dialog, DialogContent } from '$lib/components/ui/dialog/index.js';
  import { Input } from '$lib/components/ui/input/index.js';
  import { Button } from '$lib/components/ui/button/index.js';
  import { authStore, authUser, type AuthUser } from '$lib/stores/authStore';
  import { get } from 'svelte/store';

  const fieldClass =
    'h-auto mt-1 py-2.5 px-3 rounded-md border-gray-300 text-gray-900 placeholder:text-gray-400 focus:border-primary focus-visible:border-primary focus-visible:ring-0';

  // --- Modal State ---
  let showAvatarModal = $state(false);
  let showProfileModal = $state(false);
  let showPasswordModal = $state(false);

  // --- User Data (from authStore, reactive) ---
  let username = $state(''); // 登錄名（不可更改）
  let nickname = $state(''); // 暱稱（顯示名稱）
  let email = $state('');
  let currentAvatarUrl = $state('/avatar/avatar_1.avif');

  // --- Form Data ---
  let formNickname = $state(''); // 編輯用的暱稱
  let formEmail = $state('');
  let currentPassword = $state('');
  let newPassword = $state('');
  let confirmPassword = $state('');

  // 新密碼規則（與註冊一致：大寫、小寫、數字、符號）
  let newPasswordRules = $derived({
    uppercase: /[A-Z]/.test(newPassword),
    lowercase: /[a-z]/.test(newPassword),
    digit: /\d/.test(newPassword),
    symbol: /[!@#$%^&*(),.?":{}|<>]/.test(newPassword),
  });
  let newPasswordValid = $derived(
    newPassword.length >= 6 &&
      newPasswordRules.uppercase &&
      newPasswordRules.lowercase &&
      newPasswordRules.digit &&
      newPasswordRules.symbol
  );

  // --- Avatar Selection ---
  let selectedAvatarUrl = $state(currentAvatarUrl);
  let selectedFile = $state<File | null>(null);
  let previewUrl = $state<string | null>(null);
  let defaultAvatars = $state<{ id: string; url: string }[]>([]);

  // --- 內容偏好（18+ 封面）---
  let adultCoversEnabled = $state(false);
  let adultSaving = $state(false);
  let adultMessage = $state('');
  let adultError = $state('');

  // --- UI State ---
  let isSubmitting = $state(false);
  let errorMessage = $state('');
  let successMessage = $state('');

  const MAX_FILE_SIZE = 500 * 1024; // 500KB
  const ALLOWED_FILE_TYPES = ['image/jpeg', 'image/png', 'image/gif', 'image/webp', 'image/avif'];

  // 會員資料載入或變更後，同步 18+ 封面偏好開關
  $effect(() => {
    const user = $authUser;
    if (user) adultCoversEnabled = user.showAdultCovers;
  });

  async function handleAdultCoversChange() {
    if (adultSaving) return;
    const next = adultCoversEnabled;
    adultSaving = true;
    adultMessage = '';
    adultError = '';
    try {
      await memberUpdateAdultCoverPreference(next);
      if (next) {
        // 開啟「全部顯示」時清除逐本重新遮罩的覆寫，確保所有封面立即放行
        clearForceMaskedAdultCovers();
      }
      setGlobalAdultCoversEnabled(next);
      const currentUser = get(authUser);
      if (currentUser) {
        authUser.set({ ...currentUser, showAdultCovers: next });
      }
      adultMessage = next
        ? '已開啟：18+ 封面將全部直接顯示'
        : '已關閉：18+ 封面將以遮罩顯示';
    } catch (err: unknown) {
      adultCoversEnabled = !next;
      adultError = err instanceof Error ? err.message : '偏好設定儲存失敗';
    } finally {
      adultSaving = false;
    }
  }

  // 將文件讀取為 base64 data URL，以便通過 JSON 發送到後端
  function fileToDataUrl(file: File): Promise<string> {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result as string);
      reader.onerror = () => reject(new Error('文件讀取失敗'));
      reader.readAsDataURL(file);
    });
  }

  // 本地系統預設頭像列表（文件均存在於 static/avatar/）
  const DEFAULT_AVATARS: { id: string; url: string }[] = [
    { id: '1', url: '/avatar/avatar_1.avif' },
    { id: '2', url: '/avatar/avatar_2.avif' },
    { id: '3', url: '/avatar/avatar_3.avif' },
    { id: '4', url: '/avatar/avatar_4.avif' },
    { id: '5', url: '/avatar/avatar_5.avif' },
    { id: '6', url: '/avatar/avatar_6.avif' },
    { id: '7', url: '/avatar/avatar_7.avif' },
    { id: '8', url: '/avatar/avatar_8.avif' },
    { id: '9', url: '/avatar/avatar_9.avif' },
    { id: '10', url: '/avatar/avatar_10.avif' },
    { id: '11', url: '/avatar/avatar_11.avif' },
    { id: '12', url: '/avatar/avatar_12.avif' },
  ];

  onMount(async () => {
    await authStore.init();
    defaultAvatars = DEFAULT_AVATARS;
  });

  // 當 authUser 變化時（如刷新頁面後 authStore.init 完成），同步到 local state
  $effect(() => {
    const u = $authUser;
    username = u?.username ?? ''; // 登錄名
    nickname = u?.nickname ?? u?.username ?? ''; // 暱稱優先，無則顯示登錄名
    email = u?.email ?? '';
    currentAvatarUrl = u?.avatar ?? '/avatar/avatar_1.avif';
    selectedAvatarUrl = currentAvatarUrl; // 預覽預設顯示用戶當前頭像，無則顯示第 1 個
    formNickname = nickname;
    formEmail = email;
  });

  function handleFileSelect(event: Event) {
    const input = event.target as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;

    if (file.size > MAX_FILE_SIZE) {
      alert(`檔案大小不能超過 ${MAX_FILE_SIZE / 1024}KB`);
      return;
    }
    if (!ALLOWED_FILE_TYPES.includes(file.type)) {
      alert('不支援的檔案格式。');
      return;
    }

    selectedFile = file;
    selectedAvatarUrl = '';
    previewUrl = URL.createObjectURL(file);
  }

  function selectDefaultAvatar(avatarUrl: string) {
    selectedAvatarUrl = avatarUrl;
    selectedFile = null;
    previewUrl = null;
  }

  async function updateAvatar() {
    isSubmitting = true;
    errorMessage = '';
    successMessage = '';
    try {
      let avatarUrl: string | null = null;
      if (selectedFile) {
        const dataUrl = await fileToDataUrl(selectedFile);
        const data = await memberUploadAvatarUrl(dataUrl);
        avatarUrl = (data as { avatar_url?: string }).avatar_url ?? dataUrl;
      } else if (selectedAvatarUrl) {
        const data = await memberUploadAvatarUrl(selectedAvatarUrl);
        avatarUrl = (data as { avatar_url?: string }).avatar_url ?? selectedAvatarUrl;
      } else {
        isSubmitting = false;
        return;
      }
      currentAvatarUrl = avatarUrl;
      // 同步頭像到 authStore（使用 set 觸發 Svelte store 響應式，確保 $authUser 更新）
      const currentUser = get(authUser);
      if (currentUser) {
        authUser.set({ ...currentUser, avatar: currentAvatarUrl });
      }
      successMessage = '頭像已更新';
    } catch (err: unknown) {
      errorMessage = err instanceof Error ? err.message : '頭像更新失敗';
    } finally {
      isSubmitting = false;
      showAvatarModal = false;
    }
  }

  async function updateProfile() {
    if (!formNickname) {
      errorMessage = '請輸入使用者名稱';
      return;
    }
    isSubmitting = true;
    errorMessage = '';
    successMessage = '';
    try {
      const data = await memberUpdateProfile(formNickname, formEmail || null);
      nickname = data.nickname ?? data.username;
      username = data.username;
      email = data.email ?? '';
      // 同步到 authStore（使用 set 觸發 Svelte store 響應式）
      const currentUser = get(authUser);
      if (currentUser) {
        authUser.set({
          ...currentUser,
          username: data.username,
          nickname: data.nickname ?? null,
          email: data.email ?? null,
        });
      }
      successMessage = '基本資料已更新';
    } catch (err: unknown) {
      errorMessage = err instanceof Error ? err.message : '基本資料修改失敗';
    } finally {
      isSubmitting = false;
      showProfileModal = false;
    }
  }

  async function updatePassword() {
    if (!currentPassword) {
      errorMessage = '請輸入目前密碼';
      return;
    }
    if (!newPasswordValid) {
      errorMessage = '新密碼需至少 6 碼，且包含大寫、小寫、數字與符號';
      return;
    }
    if (newPassword !== confirmPassword) {
      errorMessage = '新密碼與確認密碼不相符。';
      return;
    }
    isSubmitting = true;
    errorMessage = '';
    successMessage = '';
    try {
      await memberChangePassword(currentPassword, newPassword);
      successMessage = '密碼已變更';
      currentPassword = '';
      newPassword = '';
      confirmPassword = '';
    } catch (err: unknown) {
      errorMessage = err instanceof Error ? err.message : '密碼修改失敗';
    } finally {
      isSubmitting = false;
      showPasswordModal = false;
    }
  }
</script>

<div class="space-y-8">
  <!-- Display Card -->
  <div class="bg-white rounded-xl shadow-sm p-8">
    <div class="flex flex-col items-center gap-4">
      <!-- Avatar Display -->
      <div class="relative group flex-shrink-0">
        <img src={currentAvatarUrl} alt="User Avatar" class="w-[120px] h-[120px] rounded-full object-cover" onerror={(event) => { const target = event.target as HTMLImageElement; target.src = '/avatar/avatar_1.avif'; }}>
        <button onclick={() => (showAvatarModal = true)} class="absolute inset-0 w-full h-full bg-black bg-opacity-50 rounded-full flex items-center justify-center text-white opacity-0 group-hover:opacity-100 transition-opacity">
          更換頭像
        </button>
      </div>
      <!-- Info Display -->
      <div class="text-center">
        <h2 class="text-2xl font-bold text-gray-800">{nickname || username}</h2>
        <p class="text-gray-500 mt-1 text-sm">{email || '未設定郵箱'}</p>
        <div class="mt-4 flex gap-4 justify-center">
          <button onclick={() => (showProfileModal = true)} class="text-base font-medium text-gray-800 hover:text-primary hover:underline transition-colors">編輯基本資料</button>
          <button onclick={() => (showPasswordModal = true)} class="text-base font-medium text-gray-800 hover:text-primary hover:underline transition-colors">變更密碼</button>
        </div>
      </div>
    </div>
  </div>

  <!-- 內容偏好 -->
  <div class="bg-white rounded-xl shadow-sm p-8">
    <h3 class="text-lg font-semibold text-gray-800">內容偏好</h3>
    <p class="text-sm text-gray-500 mt-1 mb-5">
      18+ 小說的封面預設會以遮罩顯示，需要逐本點擊才能查看。
    </p>
    <label class="flex items-start gap-3 cursor-pointer select-none">
      <input
        type="checkbox"
        bind:checked={adultCoversEnabled}
        onchange={handleAdultCoversChange}
        disabled={adultSaving}
        class="mt-1 h-4 w-4 shrink-0 cursor-pointer accent-[#e60000]"
      />
      <span class="flex-1">
        <span class="block text-base font-medium text-gray-800">全部顯示 18+ 封面</span>
        <span class="mt-1 block text-sm text-gray-500">
          開啟後所有 18+ 封面直接顯示，不再需要逐本點開；設定會同步至你的帳號。
        </span>
      </span>
    </label>
    {#if adultSaving}
      <p class="mt-3 text-sm text-gray-500">儲存中...</p>
    {/if}
    {#if adultMessage}
      <p class="mt-3 text-sm text-emerald-600">{adultMessage}</p>
    {/if}
    {#if adultError}
      <p class="mt-3 text-sm text-red-600">{adultError}</p>
    {/if}
  </div>
</div>

<!-- Avatar Modal -->
<Dialog bind:open={showAvatarModal}>
  <DialogContent showCloseButton={false} class="sm:max-w-2xl rounded-lg p-8 text-base data-open:animate-none data-closed:animate-none">
    <h3 class="text-xl font-semibold mb-6">更換頭像</h3>
    <div class="flex items-center gap-6 mb-6">
      <img src={previewUrl || selectedAvatarUrl} alt="Avatar Preview" class="w-24 h-24 rounded-full object-cover bg-gray-100" onerror={(event) => { const target = event.target as HTMLImageElement; target.src = '/avatar/avatar_1.avif'; }}>
      <label for="avatar-upload" class="cursor-pointer rounded-md border border-gray-300 bg-white px-4 py-2 text-sm font-medium text-gray-700 shadow-sm hover:bg-gray-50">
        上傳新頭像
      </label>
      <input type="file" id="avatar-upload" class="hidden" onchange={handleFileSelect} accept={ALLOWED_FILE_TYPES.join(',')}>
    </div>
    <p class="text-xs text-gray-500 mb-4">檔案格式：JPG, PNG, GIF, WEBP, AVIF。大小限制：500KB。</p>
    <p class="text-sm font-medium text-gray-700 mb-2">或選擇系統預設頭像：</p>
    <div class="grid grid-cols-6 gap-4 mb-8">
      {#each defaultAvatars as avatar}
        <button onclick={() => selectDefaultAvatar(avatar.url)} class="p-0 w-16 h-16 rounded-full focus:outline-none relative" class:ring-2={selectedAvatarUrl === avatar.url} class:ring-primary={selectedAvatarUrl === avatar.url}>
          <img src={avatar.url} alt="Default Avatar" class="w-full h-full rounded-full object-cover" onerror={(event) => { const target = event.target as HTMLImageElement; target.style.display = 'none'; }}>
        </button>
      {/each}
    </div>
    <div class="flex justify-end gap-4">
      <Button variant="outline" onclick={() => (showAvatarModal = false)} class="h-auto px-4 py-2 rounded-md text-gray-700 bg-gray-100 hover:bg-gray-200 border-0">取消</Button>
      <Button onclick={updateAvatar} disabled={isSubmitting} class="h-auto px-4 py-2 rounded-md text-white bg-primary hover:bg-red-700 disabled:bg-gray-400 disabled:opacity-100">
        {isSubmitting ? '儲存中...' : '儲存頭像'}
      </Button>
    </div>
  </DialogContent>
</Dialog>

<!-- Profile Modal -->
<Dialog bind:open={showProfileModal}>
  <DialogContent showCloseButton={false} class="sm:max-w-lg rounded-lg p-8 text-base data-open:animate-none data-closed:animate-none">
    <form onsubmit={(e) => { e.preventDefault(); updateProfile(); }}>
      <h3 class="text-xl font-semibold mb-6">編輯基本資料</h3>
      <div class="space-y-6">
        <div>
          <label for="form-login-name" class="block text-sm font-medium text-gray-700">用戶登錄名（不可更改）</label>
          <Input type="text" id="form-login-name" bind:value={username} class={fieldClass} readonly />
        </div>
        <div>
          <label for="form-nickname" class="block text-sm font-medium text-gray-700">使用者名稱（暱稱）</label>
          <Input type="text" id="form-nickname" bind:value={formNickname} class={fieldClass} />
        </div>
        <div>
          <label for="form-email" class="block text-sm font-medium text-gray-700">電子郵件</label>
          <Input type="email" id="form-email" bind:value={formEmail} class={fieldClass} />
        </div>
      </div>
      <div class="flex justify-end gap-4 mt-8">
        <Button type="button" variant="outline" onclick={() => (showProfileModal = false)} class="h-auto px-4 py-2 rounded-md text-gray-700 bg-gray-100 hover:bg-gray-200 border-0">取消</Button>
        <Button type="submit" disabled={isSubmitting} class="h-auto px-4 py-2 rounded-md text-white bg-primary hover:bg-red-700 disabled:bg-gray-400 disabled:opacity-100">
          {isSubmitting ? '儲存中...' : '儲存變更'}
        </Button>
      </div>
    </form>
  </DialogContent>
</Dialog>

<!-- Password Modal -->
<Dialog bind:open={showPasswordModal}>
  <DialogContent showCloseButton={false} class="sm:max-w-lg rounded-lg p-8 text-base data-open:animate-none data-closed:animate-none">
    <form onsubmit={(e) => { e.preventDefault(); updatePassword(); }}>
      <h3 class="text-xl font-semibold mb-6">變更密碼</h3>
      <div class="space-y-6">
        <div>
          <label for="current-password" class="block text-sm font-medium text-gray-700">目前密碼</label>
          <Input type="password" id="current-password" bind:value={currentPassword} class={fieldClass} />
        </div>
        <div>
          <label for="new-password" class="block text-sm font-medium text-gray-700">新密碼</label>
          <Input type="password" id="new-password" bind:value={newPassword} class={fieldClass} />
          <div class="mt-2 grid grid-cols-2 gap-1.5 text-xs">
            <span class={newPasswordRules.uppercase ? 'text-green-600' : 'text-gray-400'}>
              {newPasswordRules.uppercase ? '✓' : '○'} 包含大寫字母
            </span>
            <span class={newPasswordRules.lowercase ? 'text-green-600' : 'text-gray-400'}>
              {newPasswordRules.lowercase ? '✓' : '○'} 包含小寫字母
            </span>
            <span class={newPasswordRules.digit ? 'text-green-600' : 'text-gray-400'}>
              {newPasswordRules.digit ? '✓' : '○'} 包含數字
            </span>
            <span class={newPasswordRules.symbol ? 'text-green-600' : 'text-gray-400'}>
              {newPasswordRules.symbol ? '✓' : '○'} 包含符號
            </span>
          </div>
        </div>
        <div>
          <label for="confirm-password" class="block text-sm font-medium text-gray-700">確認新密碼</label>
          <Input type="password" id="confirm-password" bind:value={confirmPassword} class={fieldClass} />
        </div>
      </div>
      {#if errorMessage}
        <p class="text-sm text-red-600 mt-4">{errorMessage}</p>
      {/if}
      <div class="flex justify-end gap-4 mt-8">
        <Button type="button" variant="outline" onclick={() => (showPasswordModal = false)} class="h-auto px-4 py-2 rounded-md text-gray-700 bg-gray-100 hover:bg-gray-200 border-0">取消</Button>
        <Button type="submit" disabled={isSubmitting} class="h-auto px-4 py-2 rounded-md text-white bg-primary hover:bg-red-700 disabled:bg-gray-400 disabled:opacity-100">
          {isSubmitting ? '儲存中...' : '更新密碼'}
        </Button>
      </div>
    </form>
  </DialogContent>
</Dialog>
