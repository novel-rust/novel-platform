<script lang="ts">
  import { settingsStore } from '$lib/stores/settingsStore';

  let { class: className = '' } = $props();

  let logoSrc = $state('/logo.svg'); // Default logo

  const nightModeMainColor = '#2a2a2a';

  settingsStore.subscribe((settings) => {
    // If the main background color is the one for night mode, switch to the white logo.
    if (settings.colorScheme.main === nightModeMainColor) {
      logoSrc = '/logo-white.svg';
    } else {
      logoSrc = '/logo.svg';
    }
  });
</script>

<a href="/" aria-label="首頁" class={className}>
  <img src={logoSrc} alt="Logo" class="h-[49px] w-[164px]" />
</a>
