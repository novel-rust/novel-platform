<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
  import LoginComponent from '$lib/components/Login.svelte';
</script>

<svelte:head>
  <title>登入 - {SITE_TITLE}</title>
</svelte:head>

<main class="bg-gray-50">
  <LoginComponent />
</main>
