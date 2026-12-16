<script lang="ts">
  import '../app.css';
  import Navbar from '$lib/components/Navbar.svelte';
  import Footer from '$lib/components/Footer.svelte';
  import ContentRatingGate from '$lib/components/ContentRatingGate.svelte';
  import { SITE_TITLE } from '$lib/constants';
  import { page } from '$app/state';

  interface Props {
    children?: import('svelte').Snippet;
    title?: string;
    navbarStatic?: boolean | undefined;
    hideHeader?: boolean;
    hideFooter?: boolean;
  }

  let { children, title, navbarStatic = undefined, hideHeader = false, hideFooter = false }: Props = $props();

  const pageTitle = $derived(title ? `${title} - ${SITE_TITLE}` : SITE_TITLE);
  let isHomePage = $derived(page.url.pathname === '/');
  let isChapterPage = $derived(page.url.pathname.startsWith('/chapter/'));
</script>

<svelte:head>
  <title>{pageTitle}</title>
</svelte:head>

<div class="flex flex-col min-h-screen" data-path={page.url.pathname}>
  {#if !hideHeader && !isChapterPage}
    <Navbar navbarStatic={navbarStatic} />
  {/if}

  <main class="flex-grow {isHomePage ? '' : (isChapterPage ? '' : 'pt-[72px]')}">
    {@render children?.()}
  </main>

  {#if !hideFooter && !isChapterPage}
    <Footer />
  {/if}
</div>

<ContentRatingGate />
