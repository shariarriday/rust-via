<script lang="ts">
  import type { ProfilesStore } from '$lib/state/profiles.svelte';

  interface Props {
    store: ProfilesStore;
  }

  let { store }: Props = $props();
  const fills = '{date}, {time}, {year}, {month}, {day} and {clipboard}';
</script>

{#each store.snippets as snippet, index (index)}
  {@const name = snippet.typed || 'new text shortcut'}
  <div class="snippet" class:off={!snippet.enabled}>
    <input type="checkbox" aria-label="Use {name}" bind:checked={snippet.enabled} />
    <input
      type="text"
      class="typed"
      spellcheck="false"
      aria-label="What you type"
      placeholder="e.g. ;mail"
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
      onclick={() => store.snippets.splice(index, 1)}
    >
      Remove
    </button>
  </div>
{:else}
  <p class="muted">No text shortcuts yet.</p>
{/each}
<button class="btn btn-sm add" onclick={() => store.addSnippet()}>New text shortcut</button>
<p class="muted small">
  Begin with a symbol, such as a semicolon, so that no normal word sets one off. The text is written
  like a macro, and also knows {fills}. Keys are read as on a US keyboard.
</p>

<style>
  .snippet {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    margin-top: 0.5rem;
  }

  .off > :not([type='checkbox']) {
    opacity: 0.6;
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
