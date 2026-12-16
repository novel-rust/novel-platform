import { writable } from 'svelte/store';

export interface Toast {
  id: number;
  message: string;
  type: 'success' | 'info' | 'warn' | 'error';
  duration?: number;
}

function createToastStore() {
  const { subscribe, update } = writable<Toast[]>([]);

  let nextId = 0;

  function add(message: string, opts?: { type?: Toast['type']; duration?: number }) {
    const id = ++nextId;
    update((toasts) => [
      ...toasts,
      { id, message, type: opts?.type ?? 'info', duration: opts?.duration ?? 3000 },
    ]);
    setTimeout(() => {
      update((toasts) => toasts.filter((t) => t.id !== id));
    }, opts?.duration ?? 3000);
  }

  function success(message: string, duration?: number) {
    add(message, { type: 'success', duration });
  }

  function info(message: string, duration?: number) {
    add(message, { type: 'info', duration });
  }

  function warn(message: string, duration?: number) {
    add(message, { type: 'warn', duration });
  }

  function error(message: string, duration?: number) {
    add(message, { type: 'error', duration });
  }

  return {
    subscribe,
    update,
    add,
    success,
    info,
    warn,
    error,
  };
}

export const toastStore = createToastStore();
