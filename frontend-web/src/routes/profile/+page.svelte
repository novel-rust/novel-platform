<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
  import UserCenterSidebar from '$lib/components/UserCenterSidebar.svelte';
  import ProfileSettings from '$lib/components/ProfileSettings.svelte';
</script>

<svelte:head>
  <title>讀者檔案 - {SITE_TITLE}</title>
</svelte:head>

<div class="mx-auto mt-10 pb-20 flex max-w-[1200px] justify-between gap-x-6">
  <aside class="w-[222px] flex-shrink-0">
    <UserCenterSidebar currentPage="profile" />
  </aside>
  <div class="w-full flex-grow">
    <ProfileSettings />
  </div>
</div>
