import { writable } from 'svelte/store';

interface ModalState {
  isOpen: boolean;
  bookId: string | null;
}

function createModalStore() {
  const { subscribe, set } = writable<ModalState>({
    isOpen: false,
    bookId: null,
  });

  return {
    subscribe,
    open: (bookId: string) => set({ isOpen: true, bookId }),
    close: () => set({ isOpen: false, bookId: null }),
  };
}

export const catalogueModalStore = createModalStore();
