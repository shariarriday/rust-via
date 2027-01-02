<script lang="ts">
  import { tick } from 'svelte';
  import { fitUnit } from '../keyboard/geometry';
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import type { ResolvedLayout } from '$lib/definition/layout';
  import type { KeycodeCodec, KeyLegend } from '$lib/keycodes/codec';
  import { layersToPrint } from '$lib/layers/print';
  import { computerKey } from '$lib/profiles/computer-keys';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';

  // A button, and the page it prints: the keyboard once for each layer.
  interface Props {
    controller: KeyboardController;
    codec: KeycodeCodec;
    layout: ResolvedLayout;
    /** What is on a key with this keycode. */
    legendOf: (code: number) => KeyLegend;
  }

  let { controller, codec, layout, legendOf }: Props = $props();

  /** What fits on Letter and A4 on their side, in pixels of 1/96 inch. Upright, it is scaled down. */
  const PAGE = { width: 960, height: 620 };
  const MAX_UNIT = 60;

  /** From then on the page is there, which only printing shows. So it cannot go too early. */
  let ready = $state(false);
  let page = $state<HTMLElement>();
  /** Keys such as F13 whose hotkeys have longer names than fit on them. Paper has no tooltips. */
  let cut = $state.raw<readonly number[]>([]);

  const layers = $derived(layersToPrint(controller.keymap, layout.keys));
  const unit = $derived(
    Math.min(
      fitUnit(layout.width, PAGE.width, MAX_UNIT),
      fitUnit(layout.height, PAGE.height, MAX_UNIT),
    ),
  );

  const codesOn = (layer: number) =>
    layout.keys.map(({ row, col }) => controller.keymap[layer]?.[row]?.[col] ?? 0);

  async function print() {
    ready = true;
    cut = [];
    await tick();
    if (page) cut = cutOn(page);
    await tick();
    window.print();
  }

  /** Lays the page out to see what does not fit. It is hidden again before anybody sees it. */
  function cutOn(page: HTMLElement): number[] {
    page.style.display = 'block';
    const isCut = [...page.querySelectorAll('.face')].map(
      ({ scrollHeight, clientHeight }) => scrollHeight > clientHeight,
    );
    page.style.display = '';
    const codes = layers.flatMap(codesOn).filter((_, index) => isCut[index]);
    return [...new Set(codes)].filter((code) => computerKey(code, codec)).sort((a, b) => a - b);
  }

  /** Beside the app, which can then be left out as a whole. */
  function besideTheApp(page: HTMLElement) {
    document.body.append(page);
    return () => page.remove();
  }
</script>

<button
  class="btn btn-sm"
  disabled={layers.length === 0}
  title="Print the keyboard, once for each layer that has anything on it"
  onclick={print}
>
  Print…
</button>

{#if ready}
  <div class="printed" bind:this={page} {@attach besideTheApp}>
    {#each layers as layer (layer)}
      {@const title = controller.model.layerTitle(layer)}
      {@const codes = codesOn(layer)}
      {@const listed = cut.filter((code) => codes.includes(code))}
      <section>
        <h2>{title}</h2>
        <KeyboardView {layout} label={title} maxUnit={unit} chrome="flat">
          {#snippet key(_, box, index)}
            {@const code = codes[index] ?? 0}
            {@const { main, top } = legendOf(code)}
            <KeyCap {box} {main} top={(listed.includes(code) && computerKey(code, codec)) || top} />
          {/snippet}
        </KeyboardView>
        {#if listed.length > 0}
          <ul aria-label="Names too long for their keys">
            {#each listed as code (code)}
              <li><strong>{computerKey(code, codec)}</strong> {legendOf(code).main}</li>
            {/each}
          </ul>
        {/if}
      </section>
    {/each}
  </div>
{/if}

<style>
  .printed {
    --key-text: #000;
    --muted: #000;

    display: none;
    color: #000;
  }

  @media print {
    @page {
      margin: 12mm;
    }

    :global(:root:has(.printed)),
    :global(body:has(> .printed)) {
      color-scheme: light;
      background: #fff;
    }

    :global(body:has(> .printed) > :not(.printed)) {
      display: none;
    }

    .printed {
      display: block;
    }
  }

  /* Not only for print, as what fits is found out before. */
  section {
    break-inside: avoid;
  }

  section + section {
    margin-top: 7mm;
  }

  h2 {
    margin: 0 0 2mm;
    font-size: 14pt;
  }

  ul {
    columns: 2;
    margin: 2mm 0 0;
    padding: 0;
    font-size: 9pt;
    list-style: none;
  }

  /* When a keyboard is wider than the page, web views scale all of it down, unless it is cut off. */
  .printed :global(.board-wrap) {
    padding: 0;
    overflow: visible;
  }

  .printed :global(.case) {
    margin: 0;
  }

  /* Lines instead of shades, which printers and web views leave out. The white is there where
     one part of a key covers the other, as on an ISO Enter. */
  .printed :global(.cap),
  .printed :global(.secondary) {
    border: 1px solid #000;
    background: #fff;
    box-shadow: none;
    print-color-adjust: exact;
  }

  .printed :global(.face) {
    background: none;
    box-shadow: none;
  }

  /* Says which one in the list it is, however long its name. */
  .printed :global(.top) {
    flex-shrink: 0;
  }
</style>
