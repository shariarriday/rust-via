<script lang="ts">
  import EntryLine from './EntryLine.svelte';
  import { short } from '$lib/profiles/check';
  import type { Snippet } from '$lib/profiles/model';
  import { deleteAndOffer } from '$lib/state/delete';
  import { goThroughLines, type Folds } from '$lib/state/folds.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    store: ProfilesStore;
    folds: Folds<Snippet>;
    toasts: ToastStore;
  }

  let { store, folds, toasts }: Props = $props();
  const fills = '{date}, {time}, {year}, {month}, {day} and {clipboard}';

  const remove = (snippet: Snippet, index: number) => () =>
    deleteAndOffer(store, toasts, {
      said: `Deleted the text shortcut${snippet.typed && ` ${snippet.typed}`}.`,
      change: () => store.snippets.splice(index, 1),
      show: () => folds.goTo(store.snippets[index]),
    });
</script>

{#if store.snippets.length}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul aria-label="Your text shortcuts" onkeydown={goThroughLines}>
    {#each store.snippets as snippet, index (snippet)}
      {@const name = snippet.typed || 'new text shortcut'}
      <EntryLine
        entry={snippet}
        {folds}
        {name}
        matter={store.matters.of(snippet)}
        bind:enabled={snippet.enabled}
      >
        {#snippet line()}
          <kbd class="key">{snippet.typed || '…'}</kbd>
          <span class="muted">becomes</span>
          <span>{short(snippet.text) || '…'}</span>
        {/snippet}
        {#snippet form()}
          <div class="snippet">
            <input
              type="text"
              class="typed"
              spellcheck="false"
              aria-label="What you type"
              placeholder="e.g. ,,mail"
              bind:value={snippet.typed}
            />
            <span class="muted">becomes</span>
            <textarea
              rows="1"
              spellcheck="false"
              aria-label="What takes its place"
              placeholder="e.g. me@example.com"
              bind:value={snippet.text}></textarea>
            <button
              class="btn btn-ghost btn-sm"
              aria-label="Remove {name}"
              onclick={() => void folds.remove(snippet, remove(snippet, index))}
            >
              Remove
            </button>
          </div>
        {/snippet}
      </EntryLine>
    {/each}
  </ul>
{:else}
  <p class="muted">No text shortcuts yet.</p>
{/if}
<button
  class="btn btn-sm add"
  {@attach folds.endAt}
  onclick={() => void folds.enter(store.addSnippet())}
>
  New text shortcut
</button>
<p class="muted small">
  Begin with a symbol or two, such as two commas, so that no normal word sets one off. Keys are read
  as on a US keyboard: on another one, use characters that are on the same keys there. The text is
  written like a macro, and also knows {fills}.
</p>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .snippet {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  .typed {
    width: 9rem;
  }

  textarea {
    flex: 1 1 14rem;
    min-width: 0;
  }

  .add {
    margin-top: 0.8rem;
  }

  .small {
    margin: 0.8rem 0 0;
    font-size: 0.85rem;
  }
</style>
