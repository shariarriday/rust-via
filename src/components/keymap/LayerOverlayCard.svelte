<script lang="ts">
  import { onMount } from 'svelte';
  import RangeField from '../common/RangeField.svelte';
  import type { KeyboardDefinition } from '$lib/definition/types';
  import { layerSettings, type LayerBackend, type LayerOverlaySettings } from '$lib/layers/model';
  import { Draft } from '$lib/state/draft.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';

  // Shows a layer on the screen while its key is held.
  interface Props {
    controller: KeyboardController;
    definition: KeyboardDefinition;
    backend: LayerBackend;
  }

  let { controller, definition, backend }: Props = $props();
  let draft = $state.raw<Draft<LayerOverlaySettings> | null>(null);
  /** Why the core shows no layer. It finds out only once another window is in front. */
  let problem = $state<string | null>(null);

  async function follow() {
    const status = await backend.layerOverlay();
    problem = status.problem;
    draft ??= new Draft(layerSettings(definition, controller.model, status.settings), (edited) =>
      backend.configureLayerOverlay(edited),
    );
  }

  onMount(() => {
    const look = () => void follow().catch(() => undefined);
    look();
    const timer = setInterval(look, 2000);
    return () => {
      clearInterval(timer);
      void draft?.flush();
    };
  });
  $effect(() => draft?.touch());
</script>

{#if draft}
  {@const settings = draft.settings}
  <section class="card" aria-label="Layers on the screen">
    <div class="card-head">
      <h2>Layers on the screen</h2>
      <label class="switch">
        <input
          type="checkbox"
          role="switch"
          aria-label="Show a layer while its key is held"
          bind:checked={settings.enabled}
        />
        {settings.enabled ? 'On' : 'Off'}
      </label>
      <p>
        Hold Fn, or another key for a layer, and the screen shows what every key does there. For
        this the app asks the keyboard 25 times a second which keys are down, except while this
        window is in front. It works out the layer and forgets the keys at once.
      </p>
    </div>
    {#if settings.enabled}
      <div class="fields">
        <RangeField
          label="Shows after"
          min={0}
          max={1000}
          step={50}
          unit=" ms"
          bind:value={settings.delay}
        />
        <label>
          <span class="muted">Base layer</span>
          <select bind:value={settings.base}>
            {#each controller.keymap as _, layer (layer)}
              <option value={layer}>{controller.model.layerTitle(layer)}</option>
            {/each}
          </select>
        </label>
      </div>
      <p class="muted small">
        The base layer is the one you type on. A keyboard that was switched to Mac uses another one,
        and cannot tell the app. Layers that stay on after their key is let go cannot be seen
        either.
      </p>
    {/if}
    {#if problem ?? draft.problem}
      <p class="error-text" role="alert">{draft.problem || problem}</p>
    {/if}
  </section>
{/if}

<style>
  .card {
    margin-top: 1rem;
  }

  .switch {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    margin-left: auto;
    font-weight: 600;
  }

  .fields {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 0.7rem 2rem;
  }

  .fields span {
    display: block;
    margin-bottom: 0.3rem;
    font-size: 0.85rem;
  }

  .small {
    margin: 0.8rem 0 0;
    font-size: 0.85rem;
  }

  .error-text {
    margin: 0.8rem 0 0;
  }
</style>
