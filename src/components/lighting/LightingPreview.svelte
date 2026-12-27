<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import LightStrip from './LightStrip.svelte';
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import { resolveLayout } from '$lib/definition/layout';
  import type { LayoutKey } from '$lib/definition/types';
  import { barColors, keyColors, toScreen, type LightingState } from '$lib/lighting/preview';
  import { drawFrame } from '$lib/lighting/strip';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import { LiveLighting } from '$lib/state/live-lighting.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';

  interface Props {
    controller: KeyboardController;
    lighting: LightingState;
    plugins: PluginsStore;
    /** The effect lights the bar too. */
    shared: boolean;
  }

  let { controller, lighting, plugins, shared }: Props = $props();
  const live = untrack(() => new LiveLighting(controller));
  onMount(() => live.watch());

  const layout = $derived(
    resolveLayout(controller.definition?.keys ?? [], controller.layoutOptions),
  );
  const model = $derived(controller.model);
  const off = $derived(plugins.lights.off);
  const owner = $derived(plugins.lights.frame && plugins.owner);

  const keys = $derived.by(() => {
    const { leds, now } = live;
    if (leds) {
      return layout.keys.map((key) => {
        const led = leds[model.led(key) ?? -1];
        return led ? toScreen(led) : null;
      });
    }
    return off ? layout.keys.map(() => null) : keyColors(lighting, layout, model, now);
  });

  const bar = $derived.by(() => {
    if (!model.lightBar) return null;
    const { leds, now } = live;
    if (leds) return model.lightBar.leds.map((led) => (leds[led] ? toScreen(leds[led]) : null));
    if (off) return [null];
    const { frame } = plugins.lights;
    if (frame) return drawFrame(frame, model.lightBar.leds.length, now);
    return barColors(lighting, model.lightBar, { bar: controller.lightBar, shared, ms: now });
  });

  /** How the app knows what it shows. */
  const source = $derived.by(() => {
    if (live.leds) return 'Live from the keyboard';
    if (off || !lighting.effect) return 'Lights off';
    return {
      exact: 'Calculated like the firmware does',
      typing: 'At rest: it lights up as you type',
      random: 'Approximate: this effect is random',
    }[lighting.effect.kind];
  });

  function legend(key: LayoutKey): string {
    const code = controller.keymap[0]?.[key.row]?.[key.col] ?? 0;
    return controller.codec?.describe(code).main ?? '';
  }
</script>

<section class="card preview" aria-label="Lighting preview">
  <div class="card-head">
    <h2>Preview</h2>
    <span class="pill" data-testid="preview-effect">{lighting.effectName}</span>
    <span class="muted source" data-testid="preview-source">{source}</span>
  </div>
  <KeyboardView {layout} decorative maxUnit={46} lightBar={model.lightBar ? strip : undefined}>
    {#snippet key(k, box, index)}
      <KeyCap {box} main={legend(k)} glow={keys[index] ?? null} />
    {/snippet}
  </KeyboardView>
  {#snippet strip()}
    <LightStrip colors={bar} />
  {/snippet}
  {#if owner}
    <p class="muted">The light bar shows <strong>{owner.name}</strong>.</p>
  {:else if model.lightBar && !bar}
    <p class="muted">
      {#if controller.lightBar?.music}
        The keyboard's microphone drives the light bar.
      {:else}
        This firmware does not tell what its light bar shows. The one in firmware/nut65 does.
      {/if}
    </p>
  {/if}
</section>

<style>
  .preview {
    padding-bottom: 0.75rem;
  }

  .pill {
    padding: 0.1rem 0.6rem;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 0.82rem;
    font-weight: 650;
  }

  .source {
    margin-left: auto;
    font-size: 0.8rem;
  }

  p {
    margin: 0.4rem 0 0;
    font-size: 0.85rem;
    text-align: center;
  }
</style>
