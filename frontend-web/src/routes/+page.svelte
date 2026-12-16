<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
  import Carousel from '$lib/components/Carousel.svelte';
  import HomeForYou from '$lib/components/HomeForYou.svelte';
  import StronglyRecommended from '$lib/components/StronglyRecommended.svelte';
  import NewBooksGuide from '$lib/components/NewBooksGuide.svelte';
  import ClassicCompleted from '$lib/components/ClassicCompleted.svelte';
  import NovelUpdate from '$lib/components/NovelUpdate.svelte';
  import type { CuratedGroup, BookSummary, StatRankedBook } from '$lib/types/api';

  let { data }: {
    data: {
      images: { src: string; alt: string; linkUrl: string }[];
      strongly: CuratedGroup | null;
      newBooks: BookSummary[];
      classic: CuratedGroup | null;
      recommendRank: StatRankedBook[];
      newRank: StatRankedBook[];
      hotRank: StatRankedBook[];
    };
  } = $props();
</script>

<svelte:head>
  <title>{SITE_TITLE}</title>
</svelte:head>

{#if data.images.length > 0}
  <div class="sticky top-0 z-10">
    <Carousel images={data.images} />
  </div>
{/if}
<div class="relative z-20 bg-[#f6f8fa]">
  <div class="relative -top-5">
    <HomeForYou />
  </div>
  <StronglyRecommended strongly={data.strongly} ranked={data.recommendRank} />
  <NewBooksGuide newBooks={data.newBooks} newBooksRank={data.newRank} />
  <ClassicCompleted classic={data.classic} ranked={data.hotRank} />
  <NovelUpdate />
</div>
