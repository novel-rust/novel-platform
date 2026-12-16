<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
</script>

<svelte:head>
	<title>404 頁面不存在 - {SITE_TITLE}</title>
</svelte:head>

<div class="flex flex-col items-center justify-center min-h-[calc(100vh-190px)] text-center">
	<img src="/404.svg" alt="404 Not Found" class="mb-8 w-[240px] h-auto" />
	<h1 class="text-6xl font-bold text-primary mb-4">404</h1>
	<p class="text-xl text-gray-700 mb-8">哎呀！抱歉，您尋找的頁面不存在。</p>
	<a href="/" class="inline-flex items-center px-6 py-3 border border-transparent text-base font-medium rounded-md shadow-sm text-white bg-primary hover:bg-primary-dark focus:outline-none focus:ring-2 focus:ring-offset-2 focus:ring-primary">
		返回首頁
	</a>
</div>
