<script lang="ts">
  import type { EditorProps } from './editors';
  import RowOption from './RowOption.svelte';
  import { describe, type Activity, type ProgressSettings } from '$lib/plugins/progress';

  let { draft, plugin, store }: EditorProps = $props();
  const settings = $derived(draft.settings as ProgressSettings);
  const activity = $derived(plugin.readings as Activity);
  const now = $derived([
    ...activity.tasks.map((task) => describe(task, 'A program')),
    ...(activity.media ? [describe(activity.media, 'Media')] : []),
  ]);
</script>

{#if now.length}
  <ul aria-label="Under way">
    {#each now as text, index (index)}<li>{text}</li>{/each}
  </ul>
{:else}
  <p class="muted">Nothing is under way. Copy a large file or play a song to try it.</p>
{/if}

<div class="fields">
  <div class="pair">
    <label class="check">
      <input type="checkbox" bind:checked={settings.tasks} /> Copies, downloads and other tasks
    </label>
    <label class="check"><input type="color" bind:value={settings.taskColor} /> Task colour</label>
  </div>
  <div class="pair">
    <label class="check">
      <input type="checkbox" bind:checked={settings.media} /> The song or film that plays
    </label>
    <label class="check">
      <input type="color" bind:value={settings.mediaColor} /> Media colour
    </label>
  </div>
  <label class="check">
    <input type="checkbox" bind:checked={settings.keys} /> Light the keys too: brighter as it goes on
  </label>
  <RowOption {store} bind:checked={settings.row} />
</div>
<p class="muted">
  Follows what programs show on their taskbar button, on Windows 11 and on Linux desktops with a
  dock. Two things at once share the bar.
</p>

<style>
  .fields {
    align-items: start;
  }

  .pair {
    display: grid;
    gap: 0.5rem;
    justify-items: start;
  }

  ul,
  p {
    margin: 0;
  }

  ul {
    padding: 0;
    list-style: none;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  p {
    font-size: 0.88rem;
  }
</style>
