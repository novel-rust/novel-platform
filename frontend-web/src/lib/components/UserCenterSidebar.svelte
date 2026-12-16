<script lang="ts">
  let { currentPage }: { currentPage: 'bookshelf' | 'history' | 'messages' | 'profile' } = $props();

  const links = [
    { id: 'bookshelf', href: '/bookshelf', label: '私藏書匣', icon: 'icon-bookshelf' },
    { id: 'history', href: '/history', label: '夜讀足跡', icon: 'icon-history' },
    { id: 'messages', href: '/messages', label: '私語信箋', icon: 'icon-message' },
    { id: 'profile', href: '/profile', label: '讀者檔案', icon: 'icon-user' },
  ] as const;
</script>

<section class="rounded-xl bg-white p-4">
  <nav class="flex flex-col gap-y-2">
    {#each links as link}
      <a
        href={link.href}
        class="flex items-center gap-x-3 rounded-md px-4 py-3 text-sm font-medium transition-colors"
        class:bg-red-50={currentPage === link.id}
        class:text-primary={currentPage === link.id}
        class:text-text-main={currentPage !== link.id}
        class:hover:bg-gray-100={currentPage !== link.id}
        aria-current={currentPage === link.id ? 'page' : undefined}
      >
        <span class="{link.icon} text-xl"></span>
        <span>{link.label}</span>
      </a>
    {/each}
  </nav>
</section>
