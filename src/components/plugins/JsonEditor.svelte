<script lang="ts">
  import { untrack } from 'svelte';
  import type { EditorProps } from './editors';
  import { errorMessage } from '$lib/utils/async';

  // For plugins the app knows nothing about: their settings as they are stored.
  let { draft, plugin }: EditorProps = $props();
  let text = $state(untrack(() => JSON.stringify(draft.settings, null, 2)));
  let problem = $state('');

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

<style>
  textarea {
    width: 100%;
  }
</style>
