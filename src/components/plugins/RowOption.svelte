<script lang="ts">
  import type { PluginsStore } from '$lib/state/plugins.svelte';

  interface Props {
    checked: boolean;
    store: PluginsStore;
  }

  // Offered where it works, and where it is on already so it can be turned off.
  let { checked = $bindable(), store }: Props = $props();
</script>

{#if store.lights.singleKeys || checked}
  <label class="check"><input type="checkbox" bind:checked /> Show it on the keys 1 to 0 too</label>
{/if}
