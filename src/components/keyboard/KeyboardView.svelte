<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { ResolvedLayout } from '$lib/definition/layout';
  import type { LayoutKey } from '$lib/definition/types';
  import { CASE_PADDING, fitUnit, keyBox, type KeyBox } from './geometry';

  interface Props {
    layout: ResolvedLayout;
    /** Renders one key, given the key, its position and its place in the layout. */
    key: Snippet<[LayoutKey, KeyBox, number]>;
    label?: string;
    /** Largest size of one key unit in pixels. */
    maxUnit?: number;
    /** `case` draws the keyboard's body around the keys; `flat` draws keys only. */
    chrome?: 'case' | 'flat';
    /** Draws the light bar along the bottom edge, if the keyboard has one. */
    lightBar?: Snippet;
    /** Purely visual: hidden from assistive technology. */
    decorative?: boolean;
  }

  let {
    layout,
    key,
    label = 'Keyboard',
    maxUnit = 62,
    chrome = 'case',
    lightBar,
    decorative = false,
  }: Props = $props();

  let available = $state(0);
  const padding = $derived(chrome === 'case' ? CASE_PADDING * 2 : 0);
  const unit = $derived(fitUnit(layout.width + padding, available, maxUnit));
</script>

<div class="board-wrap" bind:clientWidth={available} aria-hidden={decorative || undefined}>
  <div
    class="case"
    class:flat={chrome === 'flat'}
    class:has-bar={lightBar !== undefined}
    style="--unit:{unit}px"
  >
    <div
      class="board"
      role={decorative ? undefined : 'group'}
      aria-label={decorative ? undefined : label}
      style="width:{layout.width * unit}px;height:{layout.height * unit}px"
    >
      {#each layout.keys as k, index (k.index)}
        {@render key(k, keyBox(k, unit), index)}
      {/each}
    </div>
    {#if lightBar}<div class="lightbar">{@render lightBar()}</div>{/if}
  </div>
</div>

<style>
  .board-wrap {
    width: 100%;
    overflow-x: auto;
    padding: 2px 2px 8px;
  }

  .case {
    position: relative;
    width: max-content;
    margin: 0 auto;
    padding: calc(var(--unit) * 0.4);
    border-radius: calc(var(--unit) * 0.34);
    background: linear-gradient(180deg, var(--case-hi), var(--case-lo));
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.08),
      inset 0 0 0 1px var(--case-edge),
      0 2px 0 rgb(0 0 0 / 0.25),
      0 18px 40px rgb(0 0 0 / 0.3);
  }

  .case.has-bar {
    padding-bottom: calc(var(--unit) * 0.62);
  }

  .case.flat {
    padding: 0;
    border-radius: 0;
    background: none;
    box-shadow: none;
  }

  .board {
    position: relative;
  }

  /* The plate that shows between the keycaps. */
  .case:not(.flat) .board::before {
    content: '';
    position: absolute;
    inset: -3px 1px 1px -3px;
    border-radius: calc(var(--unit) * 0.1);
    background: var(--plate);
    box-shadow: inset 0 2px 6px rgb(0 0 0 / 0.55);
  }

  .lightbar {
    position: absolute;
    left: 50%;
    bottom: calc(var(--unit) * 0.2);
    width: 84%;
    height: max(4px, calc(var(--unit) * 0.09));
    transform: translateX(-50%);
  }
</style>
