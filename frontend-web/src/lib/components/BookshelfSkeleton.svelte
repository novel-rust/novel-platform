<div class="w-full animate-pulse">
  <div class="flex items-center justify-between pb-6 border-b border-gray-100">
    <div class="h-8 bg-gray-300 rounded w-32"></div>
  </div>
  <div class="pt-8 space-y-8">
    {#each Array(5) as _}
      <div class="flex h-[140px] items-center">
        <div class="mr-5 h-[140px] w-[105px] shrink-0 rounded-md bg-gray-300"></div>
        <div class="flex h-full flex-grow flex-col py-1">
          <div class="h-6 w-3/4 rounded bg-gray-300 mb-3"></div>
          <div class="h-4 w-1/2 rounded bg-gray-300 mb-4"></div>
          <div class="h-4 w-5/6 rounded bg-gray-300 mb-auto"></div>
          <div class="h-4 w-1/3 rounded bg-gray-300"></div>
        </div>
        <div class="ml-6 flex w-40 shrink-0 flex-col items-center justify-center">
            <div class="h-5 w-24 rounded bg-gray-300 mb-3"></div>
            <div class="h-9 w-32 rounded-full bg-gray-300 mb-2"></div>
            <div class="h-9 w-32 rounded-full bg-gray-300"></div>
        </div>
      </div>
    {/each}
  </div>
</div>
