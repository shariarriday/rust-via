<script lang="ts">
  import { tick } from 'svelte';
  import type { EditorProps } from './editors';
  import RangeField from '../common/RangeField.svelte';
  import type { ScreenLight } from '$lib/plugins/model';
  import { describeFollowing, displayLabel } from '$lib/profiles/model';
  import { errorMessage } from '$lib/utils/async';

  let { draft, plugin, store, profiles }: EditorProps = $props();
  const settings = $derived(draft.settings as ScreenLight);
  const matching = $derived(profiles?.matching ?? []);
  let problem = $state('');
  let shared = $state(false);
  let said = $state<HTMLElement>();

  async function share() {
    try {
      await draft.flush();
      await profiles?.shareScreenLight();
      problem = '';
      shared = true;
      await tick();
      // The button that was pressed is gone, and this says what came of it.
      said?.focus();
    } catch (error) {
      problem = errorMessage(error);
    }
  }
</script>

{#if profiles?.ownWay}
  <div class="own">
    <p>
      Profiles that match the screen's colour still follow it in their own way, as they did before
      an update: {describeFollowing(profiles.ownWay)}.
    </p>
    <button class="btn btn-sm" onclick={share}>Use these settings for them too</button>
  </div>
{:else if matching.length || shared}
  <p class="muted" tabindex="-1" bind:this={said}>
    {#if shared}Done. Profiles that match the screen's colour use these settings from now on.{/if}
    {#if matching.length}{matching.length === 1 ? 'The profile' : 'The profiles'}
      {matching.join(', ')}
      {matching.length === 1 ? 'matches' : 'match'} the screen's colour with these settings{plugin.enabled
        ? ''
        : ', also while this is off'}. Profiles rest while this window is in front, so switch to
      another one to see it.{/if}
  </p>
{/if}
{#if problem}<p class="error-text" role="alert">{problem}</p>{/if}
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
  <label>
    <span class="label">Colour of the keys</span>
    <select bind:value={settings.mode}>
      <option value="vivid">Vivid: colourful areas count most</option>
      <option value="average">Average of the whole screen</option>
      <option value="edge">Average along the bottom, as on the light bar</option>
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
    <input type="checkbox" bind:checked={settings.followBrightness} />
    Keys as bright as the screen
  </label>
  {#if plugin.enabled}
    <label class="check">
      <input type="checkbox" bind:checked={settings.keys} /> Light the keys too
    </label>
  {/if}
</div>
{#if store.displaysProblem}<p class="error-text">{store.displaysProblem}</p>{/if}

<style>
  p {
    margin: 0;
    font-size: 0.88rem;
  }

  .own {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem 1rem;
  }
</style>
