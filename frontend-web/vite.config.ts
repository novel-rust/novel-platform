import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import adapter from '@sveltejs/adapter-static';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [
    sveltekit({
      // 靜態 SPA（rust-embed 嵌入用）：所有動態路由 fallback 到 index.html，
      // load 函式於瀏覽器端執行（apiClient 的 mock / 真實後端）。
      adapter: adapter({
        fallback: 'index.html',
        pages: 'build',
        assets: 'build'
      }),
      preprocess: vitePreprocess(),
      // SvelteKit 3 removed the built-in `$lib` alias; re-register it (same as Kit 2).
      alias: {
        $lib: './src/lib',
        '$lib/*': './src/lib/*'
      }
    }),
    tailwindcss()
  ],
  server: {
    proxy: {
      // 真實後端（reader API / 封面 / 輪播圖），對齊 frontend-reader 的 vite proxy
      '/api': {
        target: 'http://127.0.0.1:8080',
        changeOrigin: true
      },
      '/covers': {
        target: 'http://127.0.0.1:8080',
        changeOrigin: true
      },
      '/banners': {
        target: 'http://127.0.0.1:8080',
        changeOrigin: true
      }
    }
  }
});
