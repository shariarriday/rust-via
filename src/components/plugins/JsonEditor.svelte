<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { EditorProps } from './editors';
  import { errorMessage } from '$lib/utils/async';

  // For plugins the app knows nothing about: their settings as they are stored.
  let { draft, plugin, store }: EditorProps = $props();
  const { id } = untrack(() => plugin);
  const { unfinished } = untrack(() => store);
  const format = (settings: object) => JSON.stringify(settings, null, 2);
  let text = $state(untrack(() => unfinished.get(id) ?? format(draft.settings)));
  let problem = $state('');
  if (untrack(() => unfinished.has(id))) edit();

  // What is wrong stays as it was typed, also while this is not on the screen.
  $effect(() => {
    if (problem || draft.problem) unfinished.set(id, text);
    else unfinished.delete(id);
  });
  // The last edit may only be refused once this is gone.
  onDestroy(async () => {
    await draft.flush();
    if (draft.problem) unfinished.set(id, text);
  });

  function edit() {
    try {
      const settings: unknown = JSON.parse(text);
      if (typeof settings !== 'object' || !settings) throw new Error('Settings start with a {.');
      draft.settings = settings;
      problem = '';
    } catch (error) {
      problem = errorMessage(error);
    }
  }

  function putBack() {
    text = format(plugin.settings);
    edit();
  }
</script>

<label>
  <span class="label">Settings</span>
  <textarea
    aria-label="Settings of {plugin.name}"
    rows="5"
    spellcheck="false"
    bind:value={text}
    oninput={edit}></textarea>
</label>
{#if problem}<p class="error-text">{problem}</p>{/if}
{#if problem || draft.problem}
  <button class="btn btn-sm" onclick={putBack}>Put the last right ones back</button>
{/if}

<style>
  textarea {
    width: 100%;
  }
</style>
