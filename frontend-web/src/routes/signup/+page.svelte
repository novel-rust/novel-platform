<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
  import SignupComponent from '$lib/components/Signup.svelte';
</script>

<svelte:head>
  <title>註冊 - {SITE_TITLE}</title>
</svelte:head>

<main class="bg-gray-50">
  <SignupComponent />
</main>
