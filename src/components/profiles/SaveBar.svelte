<script lang="ts">
  import type { Entry } from '$lib/state/matters.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';

  // Saves what the Hotkeys and the Profiles tab edit, as the two belong together. It stays
  // in view while there is something to save.
  interface Props {
    store: ProfilesStore;
    toasts: ToastStore;
    /** Shows an entry that is unfinished or wrong. */
    onshow?: ((entry: Entry) => void) | undefined;
    /** Offers to try the hotkeys, once they are saved. */
    ontry?: (() => void) | undefined;
    /** Where the entries are, when that is not in this tab: ` in the Hotkeys tab`. */
    where?: string;
  }

  let { store, toasts, onshow, ontry, where = '' }: Props = $props();
  const amiss = $derived(store.amiss.all);
  const unfinished = $derived(store.amiss.unfinished.length);
  const wrong = $derived(store.amiss.wrong.length);
  const says = $derived([wrong && 'wrong', unfinished && 'unfinished'].filter(Boolean));
  let shown = $state.raw<Entry>();
  /** It takes more rows in a narrow window. */
  let height = $state(0);
  $effect(() => {
    const { style } = document.documentElement;
    style.setProperty('--save-bar', `${height}px`);
    return () => style.removeProperty('--save-bar');
  });

  /** Each press goes on to the next one. */
  function showNext() {
    const at = shown ? amiss.indexOf(shown) : -1;
    shown = amiss[(at + 1) % amiss.length];
    if (shown) onshow?.(shown);
  }

  async function save() {
    try {
      await store.save();
      if (ontry) toasts.offer('success', 'Changes saved.', { label: 'Try it', run: ontry });
      else toasts.push('success', 'Changes saved.');
    } catch (error) {
      toasts.push('error', `Could not save: ${errorMessage(error)}`);
    }
  }
</script>

<div class="save-bar" class:waiting={store.dirty} bind:offsetHeight={height}>
  {#if amiss.length}
    <div class="amiss">
      {#if wrong}
        <span class="error-text">
          {wrong === 1
            ? `1 entry${where} is wrong. Put it right to save.`
            : `${wrong} entries${where} are wrong. Put them right to save.`}
        </span>
      {/if}
      {#if unfinished}
        <span>
          {unfinished} unfinished{where}: kept, but {unfinished === 1 ? 'does' : 'do'} nothing yet.
        </span>
      {/if}
      {#if onshow}
        <button
          class="btn btn-ghost btn-sm"
          aria-label="Show what is {says.join(' or ')}{where}"
          onclick={showNext}
        >
          Show
        </button>
      {/if}
    </div>
  {/if}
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

  .amiss {
    flex: 1 1 14rem;
    font-size: 0.9rem;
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
      scroll-padding-bottom: calc(var(--save-bar) + 1rem);
    }

    :global(html:has(.save-bar.waiting) .toasts) {
      bottom: calc(var(--save-bar) + 1rem);
    }
  }
</style>
