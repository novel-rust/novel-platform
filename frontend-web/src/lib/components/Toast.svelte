<script lang="ts">
  import { toastStore, type Toast } from '$lib/stores/toastStore';

  let toasts = $state<Toast[]>([]);

  $effect(() => {
    const unsubscribe = toastStore.subscribe((value) => {
      toasts = value;
    });
    return unsubscribe;
  });

  const typeStyle: Record<Toast['type'], string> = {
    success: 'bg-[#e60000] text-white',
    info: 'bg-[#666] text-white',
    warn: 'bg-[#f59e0b] text-white',
    error: 'bg-[#dc2626] text-white',
  };

  function dismiss(id: number) {
    toastStore.update((toasts) => toasts.filter((t) => t.id !== id));
  }
</script>

<div class="fixed bottom-6 right-6 z-[60] flex flex-col gap-2 pointer-events-none">
  {#each toasts as toast (toast.id)}
    <div
      class="pointer-events-auto flex items-center gap-3 px-4 py-3 rounded-xl text-sm font-medium shadow-lg shadow-black/20 toast-entry {typeStyle[toast.type]}"
    >
      <span>{toast.message}</span>
      <button
        type="button"
        class="ml-2 opacity-60 hover:opacity-100"
        onclick={() => dismiss(toast.id)}
      >
        <svg class="w-4 h-4" fill="none" viewBox="0 0 24 24" stroke="currentColor">
          <path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M6 18L18 6M6 6l12 12" />
        </svg>
      </button>
    </div>
  {/each}
</div>

<style>
  .toast-entry {
    animation: toastSlideIn 0.35s ease-out forwards;
  }

  @keyframes toastSlideIn {
    from {
      opacity: 0;
      transform: translateX(24px);
    }
    to {
      opacity: 1;
      transform: translateX(0);
    }
  }
</style>
