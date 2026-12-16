<script lang="ts">
  import { onMount } from 'svelte';
  import { browser } from '$app/env';
  import { Pagination, Autoplay } from 'swiper/modules';
  // @ts-ignore - swiper CSS 為 side-effect import，無型別宣告
  import 'swiper/css';
  // @ts-ignore
  import 'swiper/css/pagination';

  let { images = [] }: { images: { src: string; alt: string; linkUrl?: string }[] } = $props();

  onMount(async () => {
    if (browser) {
      const { default: Swiper } = await import('swiper');

      new Swiper('.swiper', {
        modules: [Pagination, Autoplay],
        loop: images.length > 3,
        autoplay: {
          delay: 5000,
          disableOnInteraction: false,
        },
        pagination: {
          el: '.swiper-pagination',
          clickable: true,
        },
      });
    }
  });
</script>

<div class="swiper w-full h-[340px]">
  <div class="swiper-wrapper">
    {#each images as image}
      <div class="swiper-slide text-center text-lg bg-white flex justify-center items-center h-full">
        {#if image.linkUrl}
          <a href={image.linkUrl} target={image.linkUrl.startsWith('/detail/') || image.linkUrl.startsWith('/chapter/') ? '_blank' : undefined} class="block w-full h-full">
            <img src={image.src} alt={image.alt} class="block w-full h-full object-cover" />
          </a>
        {:else}
          <img src={image.src} alt={image.alt} class="block w-full h-full object-cover" />
        {/if}
      </div>
    {/each}
  </div>
  <div class="swiper-pagination"></div>
</div>
