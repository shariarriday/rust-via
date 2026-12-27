<script lang="ts">
  import type { EditorProps } from './editors';
  import RangeField from '../common/RangeField.svelte';
  import type { MusicSettings } from '$lib/plugins/model';

  let { draft }: EditorProps = $props();
  const settings = $derived(draft.settings as MusicSettings);
</script>

<div class="fields">
  <label>
    <span class="label">Style</span>
    <select bind:value={settings.style}>
      <option value="spectrum">Spectrum: bass on the left, treble on the right</option>
      <option value="pulse">Pulse: the whole bar beats</option>
      <option value="level">Level: fills up with the volume</option>
    </select>
  </label>
  <RangeField
    label="Sensitivity"
    min={25}
    max={400}
    step={5}
    unit="%"
    bind:value={settings.sensitivity}
  />
  <RangeField
    label="Smoothing"
    min={0}
    max={95}
    step={5}
    unit="%"
    bind:value={settings.smoothing}
  />
  <label class="check">
    <input type="checkbox" bind:checked={settings.rainbow} /> Rainbow colours
  </label>
  {#if !settings.rainbow}
    <label class="check"><input type="color" bind:value={settings.color} /> Colour</label>
  {/if}
  <label class="check">
    <input type="checkbox" bind:checked={settings.keys} /> Light the keys too
  </label>
</div>
