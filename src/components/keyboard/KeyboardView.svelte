<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { ResolvedLayout } from '$lib/definition/layout';
  import type { LayoutKey } from '$lib/definition/types';
  import { CASE_PADDING, fitUnit, keyBox, type KeyBox } from './geometry';

  interface Props {
    layout: ResolvedLayout;
    /** Renders one key, given the key and its position. */
    key: Snippet<[LayoutKey, KeyBox]>;
    label?: string;
    /** Largest size of one key unit in pixels. */
    maxUnit?: number;
    /** `case` draws the keyboard's body around the keys; `flat` draws keys only. */
    chrome?: 'case' | 'flat';
    /** CSS background of the light bar along the bottom edge, if the keyboard has one. */
    lightBar?: string | Snippet | null;
    /** How the backlight animates; keys opt in by passing `glow` to KeyCap. */
    animation?: 'none' | 'breathing' | 'rainbow' | 'sparkle';
    /** Seconds per animation cycle. */
    period?: number;
    /** Purely visual: hidden from assistive technology. */
    decorative?: boolean;
  }

  let {
    layout,
    key,
    label = 'Keyboard',
    maxUnit = 62,
    chrome = 'case',
    lightBar = null,
    animation = 'none',
    period = 6,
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
    class:has-bar={lightBar !== null}
    style="--unit:{unit}px;--period:{period}s"
  >
    <div
      class="board anim-{animation}"
      role={decorative ? undefined : 'group'}
      aria-label={decorative ? undefined : label}
      style="width:{layout.width * unit}px;height:{layout.height * unit}px"
    >
      {#each layout.keys as k (k.index)}
        {@render key(k, keyBox(k, unit))}
      {/each}
    </div>
    {#if typeof lightBar === 'function'}
      <div class="lightbar meter">{@render lightBar()}</div>
    {:else if lightBar !== null}
      <div class="lightbar" style="--bar:{lightBar}"></div>
    {/if}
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
    border-radius: 999px;
    background: var(--bar);
    background-size: 200% 100%;
    animation: bar-flow 8s linear infinite;
  }

  .meter {
    animation: none;
  }

  .lightbar:not(.meter)::after {
    content: '';
    position: absolute;
    inset: -3px -4px;
    z-index: -1;
    border-radius: inherit;
    background: inherit;
    filter: blur(calc(var(--unit) * 0.2));
    opacity: 0.85;
  }

  .anim-rainbow {
    animation: hue-spin var(--period) linear infinite;
  }

  .anim-breathing :global(.halo) {
    animation: breathe var(--period) ease-in-out infinite;
  }

  .anim-sparkle :global(.halo) {
    animation: twinkle var(--period) ease-in-out infinite;
    animation-delay: var(--delay, 0s);
  }

  @keyframes hue-spin {
    to {
      filter: hue-rotate(360deg);
    }
  }

  @keyframes breathe {
    0%,
    100% {
      opacity: 0.12;
    }
    50% {
      opacity: 1;
    }
  }

  @keyframes twinkle {
    0%,
    100% {
      opacity: 0.08;
    }
    50% {
      opacity: 1;
    }
  }

  @keyframes bar-flow {
    to {
      background-position: 200% 0;
    }
  }
</style>
