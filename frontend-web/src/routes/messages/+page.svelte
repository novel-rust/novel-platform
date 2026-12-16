<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
  import UserCenterSidebar from '$lib/components/UserCenterSidebar.svelte';
  import MessageList from '$lib/components/MessageList.svelte';
</script>

<svelte:head>
  <title>私語信箋 - {SITE_TITLE}</title>
</svelte:head>

<div class="mx-auto mt-10 pb-20 flex max-w-[1200px] justify-between gap-x-6">
  <aside class="w-[222px] flex-shrink-0">
    <UserCenterSidebar currentPage="messages" />
  </aside>
  <div class="w-full flex-grow">
    <MessageList />
  </div>
</div>
