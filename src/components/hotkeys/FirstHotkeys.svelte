<script lang="ts">
  import type { Legends } from '$lib/keycodes/legends';
  import { startersLeft, type Starter } from '$lib/profiles/starters';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';

  // Ready-made hotkeys, for as long as none was saved.
  interface Props {
    store: ProfilesStore;
    /** What the keys write on this computer, if that is known. */
    legends: Legends | null;
    onadd: (starter: Starter) => void;
  }

  let { store, legends, onadd }: Props = $props();
  const id = $props.id();
  const left = $derived(startersLeft(store.profiles, store.snippets, legends));
</script>

{#if left.length}
  <h3 id="{id}-title">Most people want some of these</h3>
  <ul aria-labelledby="{id}-title">
    {#each left as starter, index (starter.title)}
      <li>
        <button class="btn btn-sm" aria-describedby="{id}-{index}" onclick={() => onadd(starter)}>
          + {starter.title}
        </button>
        <span id="{id}-{index}" class="muted">{starter.hint}</span>
      </li>
    {/each}
  </ul>
{/if}

<style>
  ul {
    display: grid;
    gap: 0.6rem;
    margin: 0 0 1rem;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem 0.8rem;
  }

  button {
    text-align: left;
  }
</style>
