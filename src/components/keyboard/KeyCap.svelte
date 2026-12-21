<script lang="ts">
  import type { KeyKind } from '$lib/keycodes/codec';
  import type { KeyBox } from './geometry';

  interface Props {
    box: KeyBox;
    main: string;
    top?: string;
    title?: string;
    kind?: KeyKind | 'plain';
    selected?: boolean;
    pressed?: boolean;
    tested?: boolean;
    /** Backlight colour shining through the key (any CSS colour). */
    glow?: string | null;
    /** Offset of this key's lighting animation, in seconds. */
    glowDelay?: number;
    /** Makes the key a button. */
    onclick?: () => void;
    testId?: string;
  }

  let {
    box,
    main,
    top = '',
    title = '',
    kind = 'plain',
    selected = false,
    pressed = false,
    tested = false,
    glow = null,
    glowDelay = 0,
    onclick,
    testId,
  }: Props = $props();

  const long = $derived(main.length > 4);
  const short = $derived([...main].length === 1);
  const label = $derived(title || main);
  const style = $derived(
    box.style + (glow ? `--glow:${glow};` : '') + (glowDelay ? `--delay:${glowDelay}s;` : ''),
  );
</script>

<svelte:element
  this={onclick ? 'button' : 'div'}
  type={onclick ? 'button' : undefined}
  class="key kind-{kind}"
  class:selected
  class:pressed
  class:tested
  class:long
  class:short
  class:glowing={glow !== null}
  {style}
  title={title || undefined}
  aria-label={label || undefined}
  aria-pressed={onclick ? selected : undefined}
  data-testid={testId}
  {onclick}
  role={onclick ? undefined : label ? 'img' : 'presentation'}
>
  {#if glow !== null}<span class="halo" aria-hidden="true"></span>{/if}
  {#if box.secondary}<span class="secondary" style={box.secondary} aria-hidden="true"></span>{/if}
  <span class="cap" aria-hidden="true">
    <span class="face">
      {#if top}<span class="top">{top}</span>{/if}
      <span class="main">{main}</span>
    </span>
  </span>
</svelte:element>

<style>
  .key {
    --u: var(--unit, 56px);
    position: absolute;
    padding: 0;
    border: none;
    background: none;
    color: var(--key-text);
    font: inherit;
    text-align: left;
  }

  button.key {
    cursor: pointer;
  }

  .cap,
  .secondary {
    position: absolute;
    border-radius: calc(var(--u) * 0.12);
    background: var(--key-skirt);
    box-shadow:
      0 1px 0 rgb(0 0 0 / 0.45),
      0 2px 5px rgb(0 0 0 / 0.22),
      inset 0 0 0 1px rgb(255 255 255 / 0.035);
    transition:
      background-color 90ms ease,
      box-shadow 90ms ease,
      transform 90ms ease;
  }

  .cap {
    inset: 0;
  }

  /* The sculpted top of the keycap, inset from its skirt. */
  .face {
    position: absolute;
    inset: calc(var(--u) * 0.035) calc(var(--u) * 0.07) calc(var(--u) * 0.12);
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: calc(var(--u) * 0.05) calc(var(--u) * 0.08);
    border-radius: calc(var(--u) * 0.09);
    background: linear-gradient(180deg, var(--key-face-hi), var(--key-face));
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.07);
    overflow: hidden;
    transition: background-color 90ms ease;
  }

  /* A small mark on keys with special roles (layers, macros, lighting…). */
  .face::after {
    content: '';
    position: absolute;
    left: 32%;
    right: 32%;
    bottom: calc(var(--u) * 0.05);
    height: 2px;
    border-radius: 2px;
    background: var(--kind, transparent);
  }

  .kind-layer {
    --kind: var(--violet);
  }

  .kind-macro,
  .kind-custom {
    --kind: var(--warning);
  }

  .kind-lighting,
  .kind-media {
    --kind: var(--success);
  }

  .top {
    font-size: max(8px, calc(var(--u) * 0.16));
    line-height: 1.1;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .main {
    font-size: max(9px, calc(var(--u) * 0.22));
    font-weight: 600;
    line-height: 1.15;
    word-break: break-word;
  }

  .short .main {
    font-size: max(10px, calc(var(--u) * 0.27));
  }

  .long .main {
    font-size: max(8px, calc(var(--u) * 0.175));
  }

  .kind-transparent .main,
  .kind-empty .main {
    color: var(--muted);
    font-weight: 500;
  }

  button.key:hover .cap {
    box-shadow:
      0 0 0 1.5px var(--accent),
      0 2px 6px rgb(0 0 0 / 0.25);
  }

  button.key:focus-visible {
    box-shadow: none;
  }

  button.key:focus-visible .cap {
    box-shadow: var(--focus-ring);
  }

  .selected .cap,
  .selected .secondary,
  button.key.selected:hover .cap {
    background: var(--accent-strong);
    box-shadow:
      0 0 0 2px var(--accent),
      0 0 18px rgb(124 157 255 / 0.45);
  }

  .selected .face {
    background: linear-gradient(
      180deg,
      color-mix(in srgb, var(--accent) 38%, var(--key-face-hi)),
      color-mix(in srgb, var(--accent) 26%, var(--key-face))
    );
  }

  .tested .cap,
  .tested .secondary {
    background: color-mix(in srgb, var(--success) 45%, var(--key-skirt));
  }

  .tested .face {
    background: color-mix(in srgb, var(--success) 24%, var(--key-face));
  }

  .pressed .cap,
  .pressed .secondary {
    background: var(--success);
    transform: translateY(2px);
    box-shadow: 0 0 16px color-mix(in srgb, var(--success) 60%, transparent);
  }

  .pressed .face {
    background: color-mix(in srgb, var(--success) 82%, white);
    color: var(--accent-contrast);
  }

  .pressed .top {
    color: inherit;
  }

  /* Backlight: a soft glow behind the key, and light through the legends. */
  .halo {
    position: absolute;
    inset: -1px;
    border-radius: calc(var(--u) * 0.14);
    background: var(--glow);
    filter: blur(calc(var(--u) * 0.12));
    animation-delay: var(--delay, 0s);
  }

  .glowing .main,
  .glowing .top {
    color: color-mix(in srgb, var(--glow) 55%, white);
    text-shadow: 0 0 6px var(--glow);
  }
</style>
