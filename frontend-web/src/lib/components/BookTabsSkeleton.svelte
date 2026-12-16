<div class="w-full mt-10 bg-white rounded-lg px-10 pt-5 pb-[60px] animate-pulse">
  <div class="border-b border-gray-100">
    <nav class="flex -mb-px space-x-8">
      <div class="whitespace-nowrap py-4 px-1 border-b-2 border-gray-200 h-12 w-16"></div>
      <div class="whitespace-nowrap py-4 px-1 border-b-2 border-transparent h-12 w-24"></div>
    </nav>
  </div>

  <div class="pt-10">
    <div class="space-y-10">
      {#each { length: 3 } as _}
        <div>
          <div class="flex items-baseline gap-x-4 mb-4">
            <div class="h-7 bg-gray-100 rounded w-32"></div>
            <div class="h-4 bg-gray-100 rounded w-48"></div>
          </div>
          <div class="grid grid-cols-2 gap-x-6">
            {#each { length: 6 } as __}
              <div class="h-12 bg-gray-100 rounded w-full"></div>
            {/each}
          </div>
        </div>
      {/each}
    </div>
  </div>
</div>
