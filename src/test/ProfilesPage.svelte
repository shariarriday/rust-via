<script lang="ts">
  import type { ComponentProps } from 'svelte';
  import ImportOffer from '../components/profiles/ImportOffer.svelte';
  import ProfilesTab from '../components/profiles/ProfilesTab.svelte';

  // The tab with the question before an import, which the app has above its tabs.
  let props: ComponentProps<typeof ProfilesTab> = $props();
  const { store, plugins, toasts } = $derived(props);
</script>

<ProfilesTab {...props} />
{#if store.offered}
  <ImportOffer {store} offer={store.offered} {plugins} {toasts} />
{/if}
