<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import RangeField from '../common/RangeField.svelte';
  import type { QuietSettings } from '$lib/lighting/quiet';
  import { Draft } from '$lib/state/draft.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';

  interface Props {
    plugins: PluginsStore;
  }

  let { plugins }: Props = $props();
  let draft = $state.raw<Draft<QuietSettings> | null>(null);

  onMount(async () => {
    const settings = await plugins.quiet().catch(() => null);
    if (settings) draft = new Draft(settings, (edited) => plugins.setQuiet(edited));
  });
  onDestroy(() => void draft?.flush());
  $effect(() => draft?.touch());
</script>

{#if draft}
  {@const settings = draft.settings}
  <section class="card" aria-label="Lights out">
    <div class="card-head">
      <h2>Lights out</h2>
      <p>
        Applies to the keys, the light bar and live lights, and never changes what the keyboard
        saves.
      </p>
    </div>
    <div class="fields">
      <label class="check">
        <input type="checkbox" bind:checked={settings.locked} />
        Off while the computer is locked or its screen is off
      </label>
      <label class="check">
        <input
          type="checkbox"
          checked={settings.idle > 0}
          onchange={(event) => (settings.idle = event.currentTarget.checked ? 10 : 0)}
        />
        Off while nobody uses the computer
      </label>
      {#if settings.idle > 0}
        <RangeField label="Off after" min={1} max={60} unit=" min" bind:value={settings.idle} />
      {/if}
      <label class="check">
        <input type="checkbox" bind:checked={settings.night} /> Dimmer at night
      </label>
      {#if settings.night}
        <div class="times">
          <label>From <input type="time" bind:value={settings.from} /></label>
          <label>to <input type="time" bind:value={settings.to} /></label>
        </div>
        <RangeField
          label="Brightness at night"
          min={0}
          max={90}
          step={5}
          unit="%"
          bind:value={settings.brightness}
        />
      {/if}
    </div>
    {#if draft.problem}<p class="error-text" role="alert">{draft.problem}</p>{/if}
  </section>
{/if}

<style>
  .card {
    margin-top: 1rem;
  }

  .fields {
    display: grid;
    gap: 0.7rem;
    justify-items: start;
    max-width: 34rem;
  }

  .check,
  .times label {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }

  .times {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
  }
</style>
