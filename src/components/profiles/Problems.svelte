<script lang="ts">
  import type { ProfilesStore } from '$lib/state/profiles.svelte';

  interface Props {
    store: ProfilesStore;
  }

  let { store }: Props = $props();
</script>

{#if store.status?.notice}
  <p class="error-text">
    {store.status.notice}
    <button class="btn btn-sm" onclick={() => store.dismissNotice()}>Got it</button>
  </p>
{/if}
{#each store.status?.problems ?? [] as problem (problem)}
  <p class="error-text">{problem}</p>
{/each}
