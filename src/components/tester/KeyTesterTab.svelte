<script lang="ts">
  import { onMount } from 'svelte';
  import TypingCard from './TypingCard.svelte';
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import { gridLayout, resolveLayout } from '$lib/definition/layout';
  import type { LayoutKey } from '$lib/definition/types';
  import { zoomKey } from '$lib/app/zoom';
  import { UnsupportedCommandError } from '$lib/hid/errors';
  import type { KeycodeCodec } from '$lib/keycodes/codec';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { TypingBackend } from '$lib/typing/stats';
  import { errorMessage, sleep } from '$lib/utils/async';

  interface Props {
    controller: KeyboardController;
    /** Pause between matrix reads, in milliseconds. */
    intervalMs?: number;
    /** Counts key presses; only the desktop app can. */
    typing?: TypingBackend | null;
    /** The keys do nothing else in this window: Enter would press a button, and Tab lead away. */
    testing?: boolean;
  }

  let { controller, intervalMs = 25, typing = null, testing = $bindable(false) }: Props = $props();

  /** A test ends so long after the last key, for whoever has neither a mouse nor a working Esc. */
  const PATIENCE_MS = 30_000;

  /** The key's base-layer legend, so presses are easy to match to keys. */
  function legend(key: LayoutKey): string {
    const codec = controller.codec as KeycodeCodec | null;
    const code = controller.keymap[0]?.[key.row]?.[key.col];
    return codec && code !== undefined ? codec.describe(code).main : '';
  }

  let matrix = $state.raw<boolean[][]>([]);
  let tested = $state.raw<ReadonlySet<string>>(new Set());
  let error = $state('');
  let anyPressSeen = $state(false);

  const layout = $derived(
    resolveLayout(controller.definition?.keys ?? [], controller.layoutOptions),
  );
  const hidden = $derived(gridLayout(layout.stackedKeys, 15));
  const total = $derived(layout.keys.length);
  const testedVisible = $derived(
    layout.keys.filter((key) => tested.has(`${key.row},${key.col}`)).length,
  );

  const isPressed = (key: LayoutKey) => matrix[key.row]?.[key.col] ?? false;

  function record(next: boolean[][]) {
    matrix = next;
    const newlyPressed: string[] = [];
    for (const [r, row] of next.entries()) {
      for (const [c, pressed] of row.entries()) {
        if (pressed && !tested.has(`${r},${c}`)) newlyPressed.push(`${r},${c}`);
      }
    }
    if (newlyPressed.length > 0) {
      tested = new Set([...tested, ...newlyPressed]);
      anyPressSeen = true;
    }
  }

  onMount(() => {
    let stopped = false;
    void (async () => {
      while (!stopped && controller.ready) {
        try {
          record(await controller.readMatrix());
        } catch (cause) {
          if (stopped) return;
          error =
            cause instanceof UnsupportedCommandError
              ? 'This firmware does not support reading key presses.'
              : `Stopped reading key presses: ${errorMessage(cause)}`;
          return;
        }
        await sleep(intervalMs);
      }
    })();
    return () => {
      stopped = true;
    };
  });

  /** Where the keys cannot be read there is nothing to test. */
  const holds = $derived(testing && !error);
  let button = $state<HTMLButtonElement>();
  /** The key that went down last, to notice when Esc is pressed twice. */
  let last = '';
  /** Counts the keys that went down. */
  let presses = $state(0);
  $effect(() => {
    void presses;
    if (!holds) return;
    const timer = setTimeout(leave, PATIENCE_MS);
    return () => clearTimeout(timer);
  });

  function turn(on: boolean) {
    testing = on;
    last = '';
  }

  /** Ends the test for whoever goes on with the keys. */
  function leave() {
    turn(false);
    button?.focus();
  }

  /** To close the window, to make everything larger, or to answer a question. */
  const isNeeded = (event: KeyboardEvent) =>
    (event.altKey && event.key === 'F4') ||
    zoomKey(event) !== null ||
    (event.target instanceof Element && event.target.closest('dialog') !== null);

  function onKey(event: KeyboardEvent, pressed: boolean) {
    if (holds && !isNeeded(event)) {
      event.preventDefault();
      event.stopPropagation();
      if (pressed && !event.repeat) {
        const twice = event.key === 'Escape' && last === 'Escape';
        last = event.key;
        presses++;
        if (twice) leave();
      }
    }
    // The demo mirrors this computer's keyboard onto the simulated switches.
    if (controller.isDemo && !event.repeat) controller.simulateKeyEvent(event.code, pressed);
  }

  function reset() {
    tested = new Set();
    anyPressSeen = false;
  }
</script>

<!-- Before anything in the page hears of them. -->
<svelte:window
  onkeydowncapture={(event) => onKey(event, true)}
  onkeyupcapture={(event) => onKey(event, false)}
/>

<div class="toolbar">
  <p class="muted" role="status">
    {#if controller.isDemo}
      Press keys on your computer's keyboard to see them light up on the demo keyboard.
    {:else}
      Press each key on the keyboard. Keys turn green once they have been detected.
    {/if}
    {#if holds}
      They do nothing else in this window until you stop. Without the mouse, press Esc twice, or no
      key for half a minute{typing ? ', or close the window with Alt+F4' : ''}.
    {:else if !error}
      Until you start testing, they also do what they always do: Tab goes on, and Enter presses a
      button.
    {/if}
  </p>
  <div class="stats">
    <span><strong data-testid="tested-count">{testedVisible}</strong> / {total} keys tested</span>
    {#if !error}
      <button class="btn" bind:this={button} onclick={() => turn(!testing)}>
        {testing ? 'Stop testing' : 'Start testing'}
      </button>
    {/if}
    <button class="btn" onclick={reset}>Reset</button>
  </div>
</div>

{#if error}<p class="error-text" role="alert">{error}</p>{/if}

<div class="stage">
  <KeyboardView {layout} label="Key tester">
    {#snippet key(k, box)}
      <KeyCap
        {box}
        main={legend(k)}
        title="Row {k.row}, column {k.col}"
        pressed={isPressed(k)}
        tested={tested.has(`${k.row},${k.col}`)}
        testId="tester-{k.row}-{k.col}"
      />
    {/snippet}
  </KeyboardView>

  {#if hidden.keys.length > 0}
    <details class="hidden-keys card">
      <summary>Hidden matrix positions <span class="muted">({hidden.keys.length})</span></summary>
      <KeyboardView layout={hidden} label="Hidden matrix positions" maxUnit={40} chrome="flat">
        {#snippet key(k, box)}
          <KeyCap
            {box}
            main=""
            title="Row {k.row}, column {k.col}"
            pressed={isPressed(k)}
            tested={tested.has(`${k.row},${k.col}`)}
          />
        {/snippet}
      </KeyboardView>
    </details>
  {/if}
</div>

{#if !anyPressSeen && !controller.isDemo && !error}
  <p class="muted hint">
    Nothing detected yet? Some firmware only reports key presses while unlocked or when built with
    <code>VIA_INSECURE</code>; in that case the tester cannot see presses.
  </p>
{/if}

{#if typing}<TypingCard {controller} {layout} {typing} />{/if}

<style>
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 0.75rem;
    margin-bottom: 0.9rem;
  }

  .toolbar p {
    flex: 1 1 24rem;
    margin: 0;
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.9rem;
  }

  .hidden-keys {
    margin-top: 1.25rem;
    padding: 0.8rem 1.1rem;
  }

  .hidden-keys summary {
    cursor: pointer;
    font-weight: 600;
    margin-bottom: 0.75rem;
  }

  .hint {
    font-size: 0.88rem;
    margin-top: 0.9rem;
  }
</style>
