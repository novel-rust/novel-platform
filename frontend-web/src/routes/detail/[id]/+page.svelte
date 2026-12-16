<script lang="ts">
  import BookMetadata from '$lib/components/BookMetadata.svelte';
  import SimilarBooks from '$lib/components/SimilarBooks.svelte';
  import OtherWorksCarousel from '$lib/components/OtherWorksCarousel.svelte';
  import OtherWorksCarouselSkeleton from '$lib/components/OtherWorksCarouselSkeleton.svelte';
  import BookTabs from '$lib/components/BookTabs.svelte';
  import HomeForYou from '$lib/components/HomeForYou.svelte';
  import Toast from '$lib/components/Toast.svelte';

  let { data } = $props();
</script>

<Toast />


<div class="mx-auto mt-10 flex max-w-[1200px] justify-between gap-5">
  <div class="w-[898px]">
    {#if data.book}
      <BookMetadata book={data.book} />
      {#if data.catalogue}
        <BookTabs book={data.book} catalogue={data.catalogue} />
      {/if}
    {:else}
      <div class="bg-white rounded-xl p-8 text-center text-gray-500">書籍不存在或載入失敗</div>
    {/if}
  </div>
  <div class="w-[282px] flex flex-col gap-5">
    <SimilarBooks bookId={data.bookId} />
    <OtherWorksCarousel>
      {#snippet placeholder()}<OtherWorksCarouselSkeleton />{/snippet}
    </OtherWorksCarousel>
  </div>
</div>
<div class="mx-auto max-w-[1200px] my-10">
  <h2 class="text-2xl font-semibold text-gray-800 mb-4">深夜延伸閱讀</h2>
  <HomeForYou limit={14} />
</div>
