<div class="flex flex-wrap justify-between gap-y-8 mt-8" role="status">
  {#each Array(10) as _}
    <div class="flex w-[401px] animate-pulse">
      <div class="w-[90px] h-[120px] shrink-0 mr-5 bg-gray-200 rounded"></div>
      <div class="flex flex-col justify-center flex-1">
        <div class="h-4 bg-gray-200 rounded w-3/4 mb-4"></div>
        <div class="h-3 bg-gray-200 rounded w-1/2 mb-2"></div>
        <div class="h-3 bg-gray-200 rounded w-full mb-2"></div>
        <div class="h-3 bg-gray-200 rounded w-full"></div>
      </div>
    </div>
  {/each}
</div>
