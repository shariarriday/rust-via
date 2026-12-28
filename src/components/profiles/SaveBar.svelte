<script lang="ts">
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';

  // Saves what the Hotkeys and the Profiles tab edit, as the two belong together. It stays
  // in view while there is something to save.
  interface Props {
    store: ProfilesStore;
    toasts: ToastStore;
  }

  let { store, toasts }: Props = $props();

  async function save() {
    try {
      await store.save();
      toasts.push('success', 'Changes saved.');
    } catch (error) {
      toasts.push('error', `Could not save: ${errorMessage(error)}`);
    }
  }
</script>

<div class="save-bar" class:waiting={store.dirty}>
  {#if store.dirty}<span class="muted">Unsaved changes</span>{/if}
  <button class="btn" disabled={!store.dirty} onclick={() => store.revert()}>Revert</button>
  <button class="btn btn-primary" disabled={!store.dirty} onclick={save}>Save changes</button>
</div>

<style>
  .save-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 0.6rem;
    margin-top: 1rem;
  }

  /* On a low window it would leave too little room for the rest. */
  @media (min-height: 28rem) {
    .waiting {
      position: sticky;
      bottom: 0;
      z-index: 10;
      padding: 0.6rem 1.3rem;
      border: 1px solid var(--border-strong);
      border-radius: var(--radius) var(--radius) 0 0;
      background: var(--surface);
      box-shadow: var(--shadow);
    }

    /* What gets the focus is scrolled to above it, and messages show there. */
    :global(html:has(.save-bar.waiting)) {
      scroll-padding-bottom: 5rem;
    }

    :global(html:has(.save-bar.waiting) .toasts) {
      bottom: 5rem;
    }
  }
</style>
