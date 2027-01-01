<script lang="ts">
  import EntryLine from './EntryLine.svelte';
  import { short } from '$lib/profiles/check';
  import type { Snippet } from '$lib/profiles/model';
  import { goThroughLines, type Folds } from '$lib/state/folds.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';

  interface Props {
    store: ProfilesStore;
    folds: Folds<Snippet>;
  }

  let { store, folds }: Props = $props();
  const fills = '{date}, {time}, {year}, {month}, {day} and {clipboard}';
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
              onclick={() => void folds.remove(snippet, () => store.snippets.splice(index, 1))}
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
