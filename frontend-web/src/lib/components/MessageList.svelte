<script lang="ts">
  import { onMount } from 'svelte';
  import { deleteMemberMessage, getAuthToken, getMemberMessages, markMemberMessageRead } from '$lib/api';
  import { toastStore } from '$lib/stores/toastStore';
  import type { Message, PaginationData } from '$lib/types/api';
  import Pagination from '$lib/components/Pagination.svelte';
  import { Dialog, DialogContent } from '$lib/components/ui/dialog/index.js';
  import { Button } from '$lib/components/ui/button/index.js';

  let messages = $state<Message[]>([]);
  let pagination = $state<PaginationData | null>(null);
  let isLoading = $state(true);
  let needLogin = $state(false);
  let currentPage = $state(1);
  let pendingDelete = $state<Message | null>(null);
  let showDeleteConfirm = $state(false);
  let isDeleting = $state(false);

  function formatRelativeTime(isoString: string): string {
    if (!isoString) return '';
    const now = new Date();
    const past = new Date(isoString);
    const diffInSeconds = Math.floor((now.getTime() - past.getTime()) / 1000);

    const minutes = Math.floor(diffInSeconds / 60);
    if (minutes < 60) return `${minutes} 分鐘前`;

    const hours = Math.floor(minutes / 60);
    if (hours < 24) return `${hours} 小時前`;

    const days = Math.floor(hours / 24);
    return `${days} 天前`;
  }

  async function fetchMessages(page: number) {
    if (!getAuthToken()) {
      needLogin = true;
      isLoading = false;
      messages = [];
      pagination = null;
      return;
    }
    isLoading = true;
    try {
      const data = await getMemberMessages(page);
      messages = (data.items ?? []).map((m: Record<string, unknown>) => ({
        id: String(m.id),
        type: String(m.type ?? ''),
        typeLabel: String(m.typeLabel ?? '訊息'),
        typeColor: String(m.typeColor ?? '#64748b'),
        title: String(m.title ?? ''),
        content: String(m.content ?? ''),
        timestamp: String(m.createdAt ?? ''),
        isRead: Boolean(m.isRead),
        isBroadcast: Boolean(m.isBroadcast),
      }));
      pagination = data.pagination;
      currentPage = data.pagination?.page ?? page;
    } catch (error) {
      console.error('Failed to fetch messages:', error);
      if ((error as { status?: number })?.status === 401) {
        needLogin = true;
      } else {
        toastStore.error('訊息載入失敗，請稍後再試');
      }
      messages = [];
      pagination = null;
    } finally {
      isLoading = false;
    }
  }

  function handlePageChange(e: { page: number }) {
    fetchMessages(e.page);
  }

  async function markAsRead(messageId: string) {
    try {
      await markMemberMessageRead(messageId);
      messages = messages.map((msg) => (msg.id === messageId ? { ...msg, isRead: true } : msg));
    } catch (error) {
      console.error('Failed to mark message as read:', error);
      toastStore.error('標記已讀失敗，請稍後再試');
    }
  }

  function requestDelete(message: Message) {
    pendingDelete = message;
    showDeleteConfirm = true;
  }

  async function confirmDelete() {
    if (!pendingDelete || isDeleting) return;
    const messageId = pendingDelete.id;
    isDeleting = true;
    try {
      await deleteMemberMessage(messageId);
      const remaining = messages.filter((msg) => msg.id !== messageId);
      messages = remaining;
      showDeleteConfirm = false;
      pendingDelete = null;
      toastStore.success('訊息已刪除');
      await fetchMessages(remaining.length === 0 && currentPage > 1 ? currentPage - 1 : currentPage);
    } catch (error) {
      console.error('Failed to delete message:', error);
      toastStore.error('刪除失敗，請稍後再試');
    } finally {
      isDeleting = false;
    }
  }

  onMount(() => {
    fetchMessages(currentPage);
  });
</script>

<section class="min-h-[calc(100vh-112px)] w-full rounded-xl bg-white px-10 pt-8">
  <div class="relative z-10 flex items-center justify-between pb-6 border-b border-gray-100">
    <h1 class="text-2xl font-semibold text-gray-800">
      私語信箋
    </h1>
  </div>
  <div class="relative z-20 pb-8 pt-4">
    {#if isLoading}
      <div class="animate-pulse space-y-4">
        {#each Array(10) as _}
          <div class="h-24 bg-gray-200 rounded-lg"></div>
        {/each}
      </div>
    {:else if needLogin}
      <div class="flex h-40 flex-col items-center justify-center gap-3 text-gray-500">
        <span>請先登入以查看您的訊息</span>
        <a
          href="/login"
          class="rounded-full bg-primary px-6 py-2 text-sm text-white hover:bg-red-700"
        >
          前往登入
        </a>
      </div>
    {:else if messages.length > 0}
      <ul class="space-y-4">
        {#each messages as message (message.id)}
          <li class="flex items-start p-4 rounded-lg transition-colors"
              class:bg-white={message.isRead}
              class:bg-red-50={!message.isRead}
              class:hover:bg-gray-100={message.isRead}
              class:hover:bg-red-100={!message.isRead}
          >
            <div class={`w-3 h-3 ${message.typeColor} rounded-full mt-1.5 flex-shrink-0`}></div>
            <div class="ml-4 flex-grow">
              <div class="flex justify-between items-center">
                <h3 class="font-semibold text-gray-800">
                  {message.title}
                  {#if message.isBroadcast}
                    <span class="ml-2 rounded bg-gray-200 px-1.5 py-0.5 text-[10px] font-normal text-gray-600">群發</span>
                  {/if}
                </h3>
                <span class="text-xs text-gray-400">{formatRelativeTime(message.timestamp)}</span>
              </div>
              <p class="text-sm text-gray-600 mt-1 line-clamp-2">{message.content}</p>
              <div class="mt-2 flex items-center gap-x-4 text-xs">
                {#if !message.isRead}
                  <button onclick={() => markAsRead(message.id)} class="text-blue-600 hover:underline">標示為已讀</button>
                {/if}
                <button onclick={() => requestDelete(message)} class="text-red-600 hover:underline">刪除</button>
              </div>
            </div>
          </li>
        {/each}
      </ul>
      {#if pagination && pagination.totalPages > 1}
        <div class="mt-8">
          <Pagination
            currentPage={pagination.page}
            totalPages={pagination.totalPages}
            onpageChange={handlePageChange}
          />
        </div>
      {/if}
    {:else}
      <div class="flex h-40 items-center justify-center text-gray-500">
        您目前沒有任何訊息。
      </div>
    {/if}
  </div>
</section>

<Dialog bind:open={showDeleteConfirm}>
  <DialogContent
    showCloseButton={false}
    class="sm:max-w-md rounded-lg p-6 text-base data-open:animate-none data-closed:animate-none"
  >
    <h3 class="text-lg font-semibold text-gray-800">確認刪除訊息</h3>
    <p class="mt-3 text-sm text-gray-600">
      {pendingDelete?.isBroadcast
        ? '此為系統群發訊息，刪除後僅從你的信箱移除，管理員仍會保留原始訊息。確定要刪除嗎？'
        : '確定要刪除這則訊息嗎？'}
    </p>
    <div class="mt-6 flex justify-end gap-3">
      <Button
        variant="outline"
        onclick={() => {
          showDeleteConfirm = false;
          pendingDelete = null;
        }}
        class="h-auto px-4 py-2 rounded-md text-gray-700 bg-gray-100 hover:bg-gray-200 border-0"
      >
        取消
      </Button>
      <Button
        onclick={confirmDelete}
        disabled={isDeleting}
        class="h-auto px-4 py-2 rounded-md text-white bg-primary hover:bg-red-700 disabled:bg-gray-400 disabled:opacity-100"
      >
        {isDeleting ? '刪除中...' : '刪除'}
      </Button>
    </div>
  </DialogContent>
</Dialog>
