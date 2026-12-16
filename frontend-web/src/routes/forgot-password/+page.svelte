<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
  import ForgotPasswordComponent from '$lib/components/ForgotPassword.svelte';
</script>

<svelte:head>
  <title>忘記密碼 - {SITE_TITLE}</title>
</svelte:head>

<main class="bg-gray-50">
  <ForgotPasswordComponent />
</main>
