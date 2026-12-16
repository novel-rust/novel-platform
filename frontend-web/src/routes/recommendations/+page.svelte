<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
  import RecommendationForm from '$lib/components/RecommendationForm.svelte';
</script>

<svelte:head>
  <title>推薦好書 - {SITE_TITLE}</title>
</svelte:head>

<main class="py-20">
  <RecommendationForm />
</main>
