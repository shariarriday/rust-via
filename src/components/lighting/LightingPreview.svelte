<script lang="ts">
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import { resolveLayout } from '$lib/definition/layout';
  import type { LayoutKey } from '$lib/definition/types';
  import type { KeycodeCodec } from '$lib/keycodes/codec';
  import { keyNoise, previewKeyColor, type LightingPreview } from '$lib/lighting/preview';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';

  interface Props {
    controller: KeyboardController;
    preview: LightingPreview;
    /** Whether to draw the keyboard's light bar. */
    lightBar: boolean;
  }

  let { controller, preview, lightBar }: Props = $props();

  const LIGHT_BAR = 'linear-gradient(90deg, #ff5f7e, #ffb457, #3fe0b0, #6f8cff, #ff5f7e)';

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
    lightBar={lightBar ? LIGHT_BAR : null}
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
