<script lang="ts">
  import type { EditorProps } from './editors';
  import RowOption from './RowOption.svelte';
  import RangeField from '../common/RangeField.svelte';
  import { describeTimer, type TimerReadings, type TimerSettings } from '$lib/plugins/timer';

  let { draft, plugin, store }: EditorProps = $props();
  const settings = $derived(draft.settings as TimerSettings);
  /** Null until the timer has started. */
  const readings = $derived(plugin.readings as TimerReadings | null);
</script>

<p role="status">{readings ? describeTimer(readings) : 'Starting…'}</p>
<div class="fields">
  <RangeField label="Work" min={5} max={120} step={5} unit=" min" bind:value={settings.work} />
  <RangeField label="Rest" min={0} max={60} unit=" min" bind:value={settings.rest} />
  <label class="check"><input type="color" bind:value={settings.workColor} /> Work colour</label>
  <label class="check"><input type="color" bind:value={settings.restColor} /> Rest colour</label>
  <label class="check">
    <input type="checkbox" bind:checked={settings.keys} /> Light the keys too: dimmer as time goes by
  </label>
  <RowOption {store} bind:checked={settings.row} />
</div>
<p class="muted">
  Turn it off and on to start over. A hotkey that turns "Focus timer" on or off does the same.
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
