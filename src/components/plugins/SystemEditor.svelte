<script lang="ts">
  import type { EditorProps } from './editors';
  import RangeField from '../common/RangeField.svelte';
  import LightStrip from '../lighting/LightStrip.svelte';
  import { drawFrame } from '$lib/lighting/strip';
  import { describeChip, systemFrame, type SystemSettings, type Vitals } from '$lib/plugins/system';

  let { draft, plugin }: EditorProps = $props();
  const settings = $derived(draft.settings as SystemSettings);
  const vitals = $derived(plugin.readings as Vitals);
  const frame = $derived(systemFrame(settings, vitals));
</script>

<div class="now">
  <span>Processor: <strong>{describeChip(vitals.cpu)}</strong></span>
  <span>Graphics card: <strong>{describeChip(vitals.gpu)}</strong></span>
</div>
{#if frame}<LightStrip colors={drawFrame(frame, 80)} />{/if}

<div class="fields">
  <label>
    <span class="label">Follow</span>
    <select bind:value={settings.measure}>
      <option value="temperature">Temperature</option>
      <option value="load">Load: how busy they are</option>
    </select>
  </label>
  <label>
    <span class="label">Of</span>
    <select bind:value={settings.chips}>
      <option value="both">Processor and graphics card</option>
      <option value="cpu">Processor</option>
      <option value="gpu">Graphics card</option>
    </select>
  </label>
  <label>
    <span class="label">Light bar</span>
    <select bind:value={settings.style}>
      <option value="color">Changes its colour</option>
      <option value="fill">Changes its colour and fills up</option>
    </select>
  </label>
  {#if settings.measure === 'temperature'}
    <RangeField
      label="Cool below"
      min={20}
      max={settings.hot - 1}
      unit=" °C"
      bind:value={settings.cool}
    />
    <RangeField
      label="Hot above"
      min={settings.cool + 1}
      max={110}
      unit=" °C"
      bind:value={settings.hot}
    />
  {/if}
  <label class="check">
    <input type="color" bind:value={settings.coolColor} />
    {settings.measure === 'load' ? 'Idle' : 'Cool'} colour
  </label>
  <label class="check">
    <input type="color" bind:value={settings.hotColor} />
    {settings.measure === 'load' ? 'Busy' : 'Hot'} colour
  </label>
  <label class="check">
    <input type="checkbox" bind:checked={settings.keys} /> Light the keys too
  </label>
</div>

<style>
  .now {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 1.4rem;
  }
</style>
