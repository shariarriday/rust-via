<script lang="ts">
  import Icon from '../common/Icon.svelte';
  import LightBarShortcuts from './LightBarShortcuts.svelte';
  import type { MenuControl } from '$lib/definition/menus';
  import type { LightBarModel } from '$lib/device/model';
  import { BAR_MODES } from '$lib/device/light-bar';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';

  interface Props {
    info: LightBarModel;
    controller: KeyboardController;
    matrix: MenuControl | undefined;
    effect: number | undefined;
    shared: boolean;
    /** Shows the Live lights tab. */
    onlivelights?: (() => void) | undefined;
  }

  let { info, controller, matrix, effect, shared, onlivelights }: Props = $props();
  const bar = $derived(controller.lightBar);
  const choices = $derived(
    matrix?.choices.filter((c) => info.sharedEffects.includes(c.value)) ?? [],
  );
  let previous = $state(1);

  function setSharedEffect(next: number) {
    if (!matrix || effect === undefined) return;
    if (!shared) previous = effect;
    controller.setMenuValue(matrix, [next < 0 ? previous : next]);
  }
</script>

<section class="card" aria-labelledby="light-bar-title">
  <div class="card-head">
    <h2 id="light-bar-title"><Icon name="bar" /> Light bar</h2>
    {#if !bar}
      <p>
        This firmware needs a key press to change the bar independently. You can also try a shared
        effect on the keys and bar.
      </p>
    {/if}
  </div>

  <div class="settings">
    {#if matrix && effect !== undefined && choices.length && matrix.choices.some((c) => c.value === 1)}
      <label>
        Keys and bar
        <select
          value={shared ? effect : -1}
          disabled={bar?.music}
          onchange={(e) => setSharedEffect(Number(e.currentTarget.value))}
        >
          <option value={-1}>Separate lighting</option>
          {#each choices as choice (choice.value)}
            <option value={choice.value}>{choice.label}</option>
          {/each}
        </select>
      </label>
      <p class="muted">
        {#if shared}
          Type to see the effect. Separate lighting returns the keys to {matrix.choices.find(
            (c) => c.value === previous,
          )?.label}.
        {:else}
          Shared effects change the backlight too. Exit music mode first.
        {/if}
      </p>
    {/if}

    {#if bar}
      <label>
        Bar mode
        <select
          value={bar.mode}
          disabled={shared || bar.music}
          onchange={(e) => controller.setLightBar({ mode: Number(e.currentTarget.value) })}
        >
          {#each BAR_MODES as mode, index (mode)}
            <option value={index}>{mode}</option>
          {/each}
        </select>
      </label>
      <label>
        <span>Bar brightness <span class="muted">{bar.brightness + 1} / 5</span></span>
        <input
          type="range"
          aria-label="Bar brightness"
          min="1"
          max="5"
          value={bar.brightness + 1}
          disabled={shared || bar.music || bar.mode === 12}
          oninput={(e) => controller.setLightBar({ brightness: e.currentTarget.valueAsNumber - 1 })}
        />
      </label>
      <label class="music">
        <input
          type="checkbox"
          role="switch"
          checked={bar.music}
          onchange={(e) => controller.setLightBar({ music: e.currentTarget.checked })}
        />
        Music mode
      </label>
      {#if bar.music}
        <p class="muted">
          The keyboard microphone drives the bar. Turn off music mode to resume lighting.
        </p>
      {/if}
    {/if}

    <LightBarShortcuts {controller} {info} />

    {#if onlivelights}
      <p class="live">
        Music, usage limits, a timer and more can show on the lights, too.
        <button class="btn btn-sm" onclick={onlivelights}>Open Live lights</button>
      </p>
    {/if}
  </div>
</section>

<style>
  .settings,
  label {
    display: grid;
    gap: 0.45rem;
    min-width: 0;
  }

  .settings {
    gap: 0.9rem;
    grid-template-columns: minmax(0, 1fr);
  }

  label {
    font-weight: 550;
  }

  select {
    width: 100%;
    min-width: 0;
  }

  p {
    margin: 0;
    font-size: 0.88rem;
  }

  .music {
    display: flex;
    align-items: center;
  }

  .live {
    display: grid;
    justify-items: start;
    gap: 0.5rem;
    border-top: 1px solid var(--border);
    padding-top: 1rem;
  }
</style>
