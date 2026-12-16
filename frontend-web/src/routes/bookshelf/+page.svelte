<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
  import UserCenterSidebar from '$lib/components/UserCenterSidebar.svelte';
  import BookshelfList from '$lib/components/BookshelfList.svelte';
</script>

<svelte:head>
  <title>私藏書匣 - {SITE_TITLE}</title>
</svelte:head>

<div class="mx-auto mt-10 pb-20 flex max-w-[1200px] justify-between gap-x-6">
  <aside class="w-[222px] flex-shrink-0">
    <UserCenterSidebar currentPage="bookshelf" />
  </aside>
  <div class="w-full flex-grow">
    <BookshelfList />
  </div>
</div>
