<script lang="ts">
  import { tick } from 'svelte';
  import { qrCodeModalStore } from '$lib/stores/toggleStore';
  import { Dialog, DialogContent } from '$lib/components/ui/dialog/index.js';
  import QRCode from 'qrcode';

  let isOpen = $state(false);
  let canvasElement = $state<HTMLCanvasElement | null>(null);

  $effect(() => {
    const unsubscribe = qrCodeModalStore.subscribe(async (value) => {
      isOpen = value;
      if (isOpen) {
        // Wait for the DOM to update after isOpen becomes true
        await tick();
        if (canvasElement) {
          generateQR();
        }
      }
    });
    return unsubscribe;
  });

  function generateQR() {
    if (!canvasElement) return;
    const url = window.location.href;
    QRCode.toCanvas(canvasElement, url, { width: 256, margin: 1 }, (error) => {
      if (error) console.error(error);
    });
  }
</script>

<Dialog bind:open={isOpen} onOpenChange={(v) => qrCodeModalStore.set(v)}>
  <DialogContent
    showCloseButton={false}
    class="w-auto max-w-none rounded-xl p-8 text-base data-open:animate-none data-closed:animate-none"
  >
    <h3 id="qr-modal-title" class="text-2xl font-semibold mb-6">掃碼閱讀</h3>
    <div class="flex justify-center">
      <canvas bind:this={canvasElement} width="256" height="256"></canvas>
    </div>
    <p class="mt-4 text-gray-600">使用手機掃描二維碼，繼續在行動裝置上閱讀。</p>
  </DialogContent>
</Dialog>
