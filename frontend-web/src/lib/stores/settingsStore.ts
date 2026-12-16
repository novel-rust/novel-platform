import { writable } from 'svelte/store';

export interface ColorScheme {
  body: string;
  main: string;
  text: string;
}

export interface Settings {
  colorScheme: ColorScheme;
  fontFamily: string;
  fontSize: number;
  pageWidth: string;
}

export const backgroundOptions = [
  { name: '預設', previewColor: '#ffffff', value: { body: '#f6f8fa', main: '#ffffff', text: '#333333' } },
  { name: '杏仁', previewColor: '#f7f2e9', value: { body: '#f7f2e9', main: '#faf8f2', text: '#5c4d3c' } },
  { name: '青草', previewColor: '#eef4ed', value: { body: '#eef4ed', main: '#f6f9f5', text: '#4a5c48' } },
  { name: '淡藤', previewColor: '#f2f2f7', value: { body: '#f2f2f7', main: '#f8f8fb', text: '#4c4c5c' } },
  { name: '灰藍', previewColor: '#eaf0f5', value: { body: '#eaf0f5', main: '#f3f7fa', text: '#425160' } },
  { name: '夜覽', previewColor: '#333333', value: { body: '#1a1a1a', main: '#2a2a2a', text: '#cccccc' } },
];

const defaultSettings: Settings = {
  colorScheme: backgroundOptions[0].value,
  fontFamily: "'PingFang TC', sans-serif",
  fontSize: 20,
  pageWidth: '1124px',
};

function createSettingsStore() {
  const storedSettings =
    typeof window !== 'undefined' ? localStorage.getItem('novelSettings') : null;
  let initialSettings = defaultSettings;

  if (storedSettings) {
    try {
      const parsed = JSON.parse(storedSettings);
      // 結構粗略驗證
      if (parsed.colorScheme && parsed.colorScheme.body) {
        initialSettings = { ...defaultSettings, ...parsed };
      }
    } catch (e) {
      console.error('Failed to parse settings from localStorage', e);
    }
  }

  const { subscribe, set, update } = writable<Settings>(initialSettings);

  subscribe((value) => {
    if (typeof window !== 'undefined') {
      localStorage.setItem('novelSettings', JSON.stringify(value));
    }
  });

  return {
    subscribe,
    set,
    update,
    reset: () => set(defaultSettings),
  };
}

export const settingsStore = createSettingsStore();
