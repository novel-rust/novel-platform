import { writable } from 'svelte/store';

export function createToggleStore(initial = false) {
  const { subscribe, set, update } = writable(initial);
  return {
    subscribe,
    toggle: () => update((v) => !v),
    set: (value: boolean) => set(value),
    open: () => set(true),
    close: () => set(false),
  };
}

export const qrCodeModalStore = createToggleStore(false);
export const reportModalStore = createToggleStore(false);
export const settingsModalStore = createToggleStore(false);
/** 章節閱讀隱私模式：開啟後正文模糊，需再點眼睛圖示恢復。 */
export const privacyModeStore = createToggleStore(false);
