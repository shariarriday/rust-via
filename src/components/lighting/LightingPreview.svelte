<script lang="ts">
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import UsageMeter from './UsageMeter.svelte';
  import type { Meter } from '$lib/lighting/usage';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import { resolveLayout } from '$lib/definition/layout';
  import type { LayoutKey } from '$lib/definition/types';
  import type { KeycodeCodec } from '$lib/keycodes/codec';
  import { keyNoise, previewKeyColor, type LightingPreview } from '$lib/lighting/preview';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';

  interface Props {
    controller: KeyboardController;
    preview: LightingPreview;
    lightBar: string | null;
    meters: Meter[];
  }

  let { controller, preview, lightBar, meters }: Props = $props();

  const codec = $derived(controller.codec as KeycodeCodec);
  const layout = $derived(
    resolveLayout(controller.definition?.keys ?? [], controller.layoutOptions),
  );

  function legend(key: LayoutKey): string {
    return codec.describe(controller.keymap[0]?.[key.row]?.[key.col] ?? 0).main;
  }
</script>

<section class="card preview" aria-label="Lighting preview">
  <div class="card-head">
    <h2>Preview</h2>
    <span class="pill" data-testid="preview-effect">{preview.effectName}</span>
    <span class="muted approx">Approximate</span>
  </div>
  <KeyboardView
    {layout}
    decorative
    maxUnit={46}
    animation={preview.animation}
    period={preview.period}
    lightBar={meters.length ? meter : lightBar}
  >
    {#snippet key(k, box)}
      <KeyCap
        {box}
        main={legend(k)}
        glow={previewKeyColor(preview, k, layout.width)}
        glowDelay={preview.animation === 'sparkle'
          ? Math.round(keyNoise(k.index + 7) * preview.period * 100) / 100
          : 0}
      />
    {/snippet}
  </KeyboardView>
  {#snippet meter()}
    <UsageMeter parts={meters} />
  {/snippet}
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

  .approx {
    margin-left: auto;
    font-size: 0.8rem;
  }
</style>
