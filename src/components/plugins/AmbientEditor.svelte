<script lang="ts">
  import type { EditorProps } from './editors';
  import RangeField from '../common/RangeField.svelte';
  import type { AmbientSettings } from '$lib/plugins/model';
  import { displayLabel } from '$lib/profiles/model';

  let { draft, store }: EditorProps = $props();
  const settings = $derived(draft.settings as AmbientSettings);
</script>

<div class="fields">
  <label>
    <span class="label">Display</span>
    <select bind:value={settings.display}>
      {#each store.displays as display, index (index)}
        <option value={index}>{displayLabel(display, index)}</option>
      {/each}
      {#if settings.display >= store.displays.length}
        <option value={settings.display}>Display {settings.display + 1} (not connected)</option>
      {/if}
    </select>
  </label>
  <RangeField label="Updates per second" min={1} max={30} bind:value={settings.rate} />
  <RangeField
    label="Smoothing"
    min={0}
    max={95}
    step={5}
    unit="%"
    bind:value={settings.smoothing}
  />
  <RangeField
    label="Saturation"
    min={0}
    max={300}
    step={10}
    unit="%"
    bind:value={settings.saturation}
  />
  <label class="check">
    <input type="checkbox" bind:checked={settings.keys} /> Light the keys too
  </label>
</div>
{#if store.displaysProblem}<p class="error-text">{store.displaysProblem}</p>{/if}
