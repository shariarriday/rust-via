<script lang="ts">
  import type { EditorProps } from './editors';
  import {
    describeMicrophone,
    type MicrophoneReadings,
    type MicrophoneSettings,
  } from '$lib/plugins/microphone';

  let { draft, plugin }: EditorProps = $props();
  const settings = $derived(draft.settings as MicrophoneSettings);
</script>

<p role="status">{describeMicrophone(plugin.readings as MicrophoneReadings)}</p>
<div class="fields">
  <label class="check"><input type="color" bind:value={settings.color} /> Listening colour</label>
  <label class="check">
    <input type="checkbox" bind:checked={settings.muted} /> Show it while muted too
  </label>
  {#if settings.muted}
    <label class="check">
      <input type="color" bind:value={settings.mutedColor} /> Muted colour
    </label>
  {/if}
  <label class="check">
    <input type="checkbox" bind:checked={settings.keys} /> Light the keys too
  </label>
</div>
<p class="muted">
  To mute with a key, add a hotkey that turns "Microphone" on or off, or one that does so while it
  is held.
</p>

<style>
  p {
    margin: 0;
    font-size: 0.88rem;
  }

  [role='status'] {
    font-weight: 600;
  }
</style>
