<script lang="ts">
  import { get } from 'svelte/store';
  import { settingsStore, type Settings, backgroundOptions } from '$lib/stores/settingsStore';
  import { settingsModalStore } from '$lib/stores/toggleStore';
  import { Dialog, DialogContent } from '$lib/components/ui/dialog/index.js';
  import { cn } from '$lib/utils.js';

  let isOpen = $state(false);
  $effect(() => {
    const unsubscribe = settingsModalStore.subscribe((v) => (isOpen = v));
    return unsubscribe;
  });

  let settings = $state<Settings>(get(settingsStore));
  $effect(() => {
    const unsubscribe = settingsStore.subscribe((v) => (settings = v));
    return unsubscribe;
  });

  const fontOptions = [
    { name: '蘋方', value: "'PingFang TC', sans-serif" },
    { name: '楷體', value: 'STKaiti, Kaiti, serif' },
    { name: '宋體', value: 'SourceHanSerifTC-Regular, SourceHanSerifTW-Regular, STSong, Simsun, serif' },
    { name: '雅黑', value: "' Microsoft JhengHei', sans-serif" },
    { name: '蘭亭黑', value: "'Lantinghei TC', sans-serif" },
  ];

  const widthOptions = [
    { name: '640', value: '640px' },
    { name: '800', value: '800px' },
    { name: '預設', value: '1124px' },
    { name: '1280', value: '1280px' },
  ];

  function updateSetting(key: keyof Settings, value: any) {
    settingsStore.update((s) => ({ ...s, [key]: value }));
  }

  function adjustFontSize(amount: number) {
    const newSize = Math.max(12, Math.min(72, settings.fontSize + amount));
    updateSetting('fontSize', newSize);
  }
</script>

<Dialog bind:open={isOpen} onOpenChange={(v) => settingsModalStore.set(v)}>
  <DialogContent
    showCloseButton={false}
    class="w-[500px] sm:max-w-[500px] rounded-xl p-6 text-base data-open:animate-none data-closed:animate-none"
  >
    <h3 id="settings-title" class="text-2xl font-semibold text-center mb-8">閱讀設定</h3>
    <div class="mb-6">
      <div id="background-label" class="block mb-3 text-base text-gray-600">閱讀背景</div>
      <div class="grid gap-2 grid-cols-[repeat(auto-fill,minmax(40px,1fr))]" role="group" aria-labelledby="background-label">
        {#each backgroundOptions as option}
          <button
            class={cn(
              'h-10 w-10 justify-self-center cursor-pointer rounded-full border transition-all duration-200',
              settings.colorScheme.main === option.value.main
                ? 'border-red-500 shadow-[0_0_0_2px_rgba(239,68,68,0.2)]'
                : 'border-gray-300'
            )}
            title={option.name}
            aria-label={option.name}
            style="background-color: {option.previewColor};"
            onclick={() => updateSetting('colorScheme', option.value)}
          ></button>
        {/each}
      </div>
    </div>
    <div class="mb-6">
      <div id="font-family-label" class="block mb-3 text-base text-gray-600">正文字體</div>
      <div class="grid gap-3 grid-cols-[repeat(auto-fill,minmax(80px,1fr))]" role="group" aria-labelledby="font-family-label">
        {#each fontOptions as option}
          <button
            class={cn(
              'p-2 cursor-pointer rounded-md border transition-all duration-200 text-center',
              settings.fontFamily === option.value
                ? 'border-red-500 text-red-500 shadow-[0_0_0_2px_rgba(239,68,68,0.2)]'
                : 'border-gray-300'
            )}
            onclick={() => updateSetting('fontFamily', option.value)}
          >{option.name}</button>
        {/each}
      </div>
    </div>
    <div class="mb-6">
      <label for="font-size-input" class="block mb-3 text-base text-gray-600">字體大小</label>
      <div class="flex items-center">
        <button
          class="h-10 w-10 text-2xl border border-gray-300 bg-[#f9fafb]"
          onclick={() => adjustFontSize(-1)}
          disabled={settings.fontSize <= 12}
          aria-label="減小字體"
        >-</button>
        <input
          id="font-size-input"
          type="number"
          bind:value={settings.fontSize}
          onchange={() => adjustFontSize(0)}
          min="12"
          max="72"
          class="h-10 w-[60px] text-center border border-gray-300 mx-[-1px] text-base"
        />
        <button
          class="h-10 w-10 text-2xl border border-gray-300 bg-[#f9fafb]"
          onclick={() => adjustFontSize(1)}
          disabled={settings.fontSize >= 72}
          aria-label="加大字體"
        >+</button>
      </div>
    </div>
    <div class="mb-6">
      <div id="page-width-label" class="block mb-3 text-base text-gray-600">頁面寬度</div>
      <div class="grid gap-3 grid-cols-[repeat(auto-fill,minmax(80px,1fr))]" role="group" aria-labelledby="page-width-label">
        {#each widthOptions as option}
          <button
            class={cn(
              'p-2 cursor-pointer rounded-md border transition-all duration-200 text-center',
              settings.pageWidth === option.value
                ? 'border-red-500 text-red-500 shadow-[0_0_0_2px_rgba(239,68,68,0.2)]'
                : 'border-gray-300'
            )}
            onclick={() => updateSetting('pageWidth', option.value)}
          >{option.name}</button>
        {/each}
      </div>
    </div>
  </DialogContent>
</Dialog>
