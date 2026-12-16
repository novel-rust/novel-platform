<script lang="ts">
  import { SITE_TITLE } from '$lib/constants';
</script>

<svelte:head>
	<title>廣告服務聯絡 - {SITE_TITLE}</title>
</svelte:head>

<main class="max-w-4xl mx-auto px-4 py-16">
	<div class="bg-white rounded-xl shadow-md p-8 md:p-12 text-center">
		<h1 class="text-3xl md:text-4xl font-bold text-gray-800 mb-4">廣告服務與合作</h1>
		<p class="text-gray-600 leading-relaxed max-w-2xl mx-auto mb-8">
			我們歡迎各種形式的廣告合作，包括但不限於橫幅廣告、內容贊助、以及品牌整合行銷。若您對我們的平台感興趣，並希望觸及廣大的閱讀愛好者，請透過以下電子郵件地址與我們的商務團隊聯絡，我們將有專人盡快回覆您。
		</p>

		<div class="inline-block bg-gray-100 p-4 rounded-lg">
			<img src="/contact-email.png" alt="聯繫郵箱" class="max-w-[300px]" />
		</div>
		<p class="text-sm text-gray-500 mt-4">（為防止機器人騷擾，郵箱地址以圖片形式顯示）</p>
	</div>
</main>
