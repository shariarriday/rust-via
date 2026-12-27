<script lang="ts">
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';

  interface Props {
    store: ProfilesStore;
    toasts: ToastStore;
    /** What the tab edits, such as `profiles`. All of it is saved together. */
    what: string;
  }

  let { store, toasts, what }: Props = $props();

  async function save() {
    try {
      await store.save();
      toasts.push('success', `${what[0]?.toUpperCase()}${what.slice(1)} saved.`);
    } catch (error) {
      toasts.push('error', `Could not save ${what}: ${errorMessage(error)}`);
    }
  }
</script>

<div class="actions">
  {#if store.dirty}<span class="muted">Unsaved changes</span>{/if}
  <button class="btn" disabled={!store.dirty} onclick={() => store.revert()}>Revert</button>
  <button class="btn btn-primary" disabled={!store.dirty} onclick={save}>Save {what}</button>
</div>

<style>
  .actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 0.6rem;
    margin-top: 1rem;
  }
</style>
