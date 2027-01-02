<script lang="ts">
  import UndoButtons from '../common/UndoButtons.svelte';
  import { tellAmiss } from '$lib/profiles/amiss';
  import type { Profile } from '$lib/profiles/model';
  import type { Undoable } from '$lib/state/edits.svelte';
  import type { Entry } from '$lib/state/matters.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  // Says that what the Hotkeys and the Profiles tab edit is saved, and what of it is not
  // active. The two belong together, so that either undoes what was done in both.
  interface Props {
    store: ProfilesStore;
    toasts: ToastStore;
    /** The tab it is on. */
    tab: 'hotkeys' | 'profiles';
    onentry: (entry: Entry) => void;
    onprofile: (profile: Profile) => void;
  }

  let { store, toasts, tab, onentry, onprofile }: Props = $props();
  const amiss = $derived([
    ...store.amiss.hotkeys.map((entry) => ({ of: entry, show: () => onentry(entry) })),
    ...store.amiss.profiles.map((profile) => ({ of: profile, show: () => onprofile(profile) })),
  ]);
  let shown = $state.raw<object>();
  let height = $state(0);
  $effect(() => {
    const { style } = document.documentElement;
    style.setProperty('--saved-line', `${height}px`);
    return () => style.removeProperty('--saved-line');
  });

  /** Each press goes on to the next one. */
  function showNext() {
    const at = amiss.findIndex(({ of }) => of === shown);
    const next = amiss[(at + 1) % amiss.length];
    shown = next?.of;
    next?.show();
  }

  /** Nobody should wonder what was undone where they cannot see it. */
  function tell(what: string, where: ReturnType<ProfilesStore['undo']>) {
    if (!where || where[tab]) return;
    const other = tab === 'hotkeys' ? 'Profiles' : 'Hotkeys';
    toasts.push('info', `${what} in the ${other} tab.`);
  }
  const edits: Undoable = {
    get canUndo() {
      return store.canUndo;
    },
    get canRedo() {
      return store.canRedo;
    },
    undo: () => tell('Undone', store.undo()),
    redo: () => tell('Done again', store.redo()),
  };
</script>

<div class="saved-line" bind:offsetHeight={height}>
  <span class="saved muted">
    {#if store.problem}
      <span class="error-text">Could not save: {store.problem}</span>
    {:else if store.waits}
      Saves when you leave this {tab === 'hotkeys' ? 'entry' : 'field'}.
    {:else}
      {store.dirty ? 'Saving…' : 'Saved.'}
    {/if}
    {#each store.unadded as { text, name }, index (index)}
      “{text}” is not added to “{name || 'Unnamed'}” yet.
    {/each}
  </span>
  <span class="amiss">
    <!-- Read out when it changes. That something is saved is not worth it each time. -->
    <span role="status">{tellAmiss(store, tab)}</span>
    {#if amiss.length}
      <button class="btn btn-ghost btn-sm" aria-label="Show what is not active" onclick={showNext}>
        Show
      </button>
    {/if}
  </span>
  <span class="edits" role="group" aria-label="Edits"><UndoButtons of={edits} /></span>
</div>

<style>
  /* It is as high whatever it says. That changes while a button is pressed, as that leaves the
     field, and a line that grew would cover the button before it is let go. */
  .saved-line {
    display: flex;
    align-items: center;
    gap: 0.2rem 1rem;
    margin-top: 1rem;
    padding: 0.35rem 1.3rem;
    border: 1px solid var(--border);
    border-radius: var(--radius) var(--radius) 0 0;
    background: var(--surface);
    font-size: 0.9rem;
  }

  .saved,
  .amiss > :first-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .amiss {
    display: flex;
    align-items: center;
    min-width: 0;
  }

  .amiss > button,
  .edits {
    flex: none;
  }

  .edits {
    display: flex;
    gap: 0.4rem;
    margin-left: auto;
  }

  @media (max-width: 56rem) {
    .saved-line {
      flex-wrap: wrap;
    }

    .saved {
      flex: 0 0 100%;
    }

    .amiss {
      flex: 1;
    }
  }

  /* On a low window it would leave too little room for the rest. */
  @media (min-height: 28rem) {
    .saved-line {
      position: sticky;
      bottom: 0;
      z-index: 10;
    }

    /* What gets the focus is scrolled to above it, and messages show there. */
    :global(html:has(.saved-line)) {
      scroll-padding-bottom: calc(var(--saved-line) + 1rem);
    }

    :global(html:has(.saved-line) .toasts) {
      bottom: calc(var(--saved-line) + 1rem);
    }
  }
</style>
