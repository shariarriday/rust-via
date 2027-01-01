<script lang="ts">
  import AccessHelp from './AccessHelp.svelte';
  import CopyButton from './common/CopyButton.svelte';
  import FileButton from './common/FileButton.svelte';
  import Icon from './common/Icon.svelte';
  import LightStrip from './lighting/LightStrip.svelte';
  import KeyboardView from './keyboard/KeyboardView.svelte';
  import KeyCap from './keyboard/KeyCap.svelte';
  import { NUT65_DEFINITION } from '$lib/definition/builtin';
  import { resolveLayout } from '$lib/definition/layout';
  import { createDemoKeyboard } from '$lib/device/demo';
  import { modelOf } from '$lib/device/models';
  import { barColors, keyColors, type LightingState } from '$lib/lighting/preview';
  import { effectNamed } from '$lib/lighting/qmk/effects';
  import type { KeyboardRefusal, NativeKeyboardInfo } from '$lib/native';
  import type { Page } from '$lib/app/model';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import { errorMessage } from '$lib/utils/async';
  import { readJsonFile } from '$lib/utils/files';
  import { formatHex } from '$lib/utils/hex';

  interface Props {
    controller: KeyboardController;
    /** Running as the desktop app (false in a plain browser, where only the demo works). */
    desktop: boolean;
    /** The keyboard plugged in right now, if any. */
    plugged: NativeKeyboardInfo | null;
    /** Why a keyboard that is there cannot be used, if so. */
    refusal?: KeyboardRefusal | null;
    onconnect: (info: NativeKeyboardInfo) => void;
    /** Opens a page in the browser. */
    onopen?: (page: Page) => void;
  }

  let { controller, desktop, plugged, refusal = null, onconnect, onopen }: Props = $props();
  let definitionError = $state('');

  const connection = $derived(controller.connection);
  const busy = $derived(connection.status === 'connecting');

  // A slowly cycling rainbow, for the illustration.
  const SHOWCASE: LightingState = {
    effectName: 'Cycle Left Right',
    effect: effectNamed('Cycle Left Right'),
    settings: { h: 0, s: 215, v: 110, speed: 20 },
  };
  const showcase = resolveLayout(NUT65_DEFINITION.keys);
  const model = modelOf(NUT65_DEFINITION.vendorId, NUT65_DEFINITION.productId);
  let now = $state(0);
  const glow = $derived(keyColors(SHOWCASE, showcase, model, now));
  const bar = $derived(
    model.lightBar && barColors(SHOWCASE, model.lightBar, { bar: null, shared: true, ms: now }),
  );

  // Rests while connecting, which must not wait for an illustration.
  $effect(() => {
    if (busy || globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return;
    const timer = setInterval(() => (now = performance.now()), 50);
    return () => clearInterval(timer);
  });

  function tryDemo() {
    void controller.connect(createDemoKeyboard(), { demo: true });
  }

  async function loadDefinition(file: File) {
    definitionError = '';
    try {
      await controller.provideDefinition(await readJsonFile(file));
    } catch (error) {
      definitionError = errorMessage(error);
    }
  }
</script>

<section class="connect">
  <div class="hero">
    <div class="intro">
      <p class="eyebrow">Local · Private · Always ready</p>
      <h1>Configure your keyboard</h1>
      <p class="lead">
        Remap keys, edit layers and macros, tune the RGB lighting and set up per-app profiles. The
        app talks to your VIA keyboard directly over USB and keeps running in the tray.
      </p>

      {#if connection.status === 'needs-definition'}
        {@const ids = `Vendor ID ${formatHex(connection.vendorId)}, product ID ${formatHex(connection.productId)}`}
        <div class="notice" role="status">
          <h2>Unknown keyboard</h2>
          <p>
            To change what is on <strong>{connection.productName || 'this keyboard'}</strong>, the
            app needs its VIA definition: a small JSON file that says which keys it has. Look for it
            on the download page of the keyboard's maker, or in the collection that VIA keeps of the
            keyboards it knows.
            {#if desktop}Hotkeys, profiles and live lights work without it.{/if}
          </p>
          <p class="row">
            <span>The right file has these numbers in it: <code>{ids}</code></span>
            <CopyButton text={ids} label="Copy the numbers" />
          </p>
          <div class="row">
            <FileButton primary onfile={loadDefinition}>Load VIA definition…</FileButton>
            {#if onopen}
              <button class="btn" onclick={() => onopen('definitions')}>
                Open VIA's collection
              </button>
            {/if}
            <button class="btn btn-ghost" onclick={() => controller.disconnect()}>Cancel</button>
          </div>
          {#if definitionError}<p class="error-text" role="alert">{definitionError}</p>{/if}
        </div>
      {:else}
        <div class="actions">
          {#if plugged}
            <button
              class="btn btn-primary btn-lg"
              onclick={() => onconnect(plugged)}
              disabled={busy}
            >
              <Icon name="plug" />
              {busy ? 'Connecting…' : `Connect ${plugged.name}`}
            </button>
          {/if}
          <button class="btn btn-lg" onclick={tryDemo} disabled={busy}>
            <Icon name="play" />
            Try the demo
          </button>
        </div>

        {#if connection.status === 'connecting'}
          <p class="muted" role="status">{connection.message}</p>
        {:else if connection.status === 'error'}
          <p class="error-text" role="alert">{connection.message}</p>
        {/if}
        {#if !desktop}
          <div class="notice" role="note">
            <h2>Running in a browser</h2>
            <p>
              Keyboards are reached through the desktop app. Here you can explore everything with
              the demo keyboard.
            </p>
          </div>
        {:else if !plugged && connection.status !== 'connecting'}
          {#if refusal}
            <AccessHelp {refusal} />
          {:else}
            <p class="muted waiting" role="status">
              Waiting for a keyboard. Plug it in with a USB cable. Hotkeys, profiles and live lights
              can be set up without it.
            </p>
          {/if}
        {/if}
      {/if}
    </div>

    <div class="showcase">
      <KeyboardView layout={showcase} decorative maxUnit={34}>
        {#snippet key(_, box, index)}
          <KeyCap {box} main="" glow={glow[index] ?? null} />
        {/snippet}
        {#snippet lightBar()}<LightStrip colors={bar} />{/snippet}
      </KeyboardView>
    </div>
  </div>

  <div class="tips">
    <div class="tip">
      <Icon name="plug" />
      <div>
        <h2>Use the USB cable</h2>
        <p class="muted">
          Settings can only be changed over USB. Switch the keyboard to wired mode; the 2.4 GHz
          dongle and Bluetooth do not carry the configuration interface.
        </p>
      </div>
    </div>
    <div class="tip">
      <Icon name="keyboard" />
      <div>
        <h2>Keyboard not found?</h2>
        <p class="muted">
          It must run VIA-compatible firmware. When the keyboard is there but may not be opened,
          this page says so, and what to do.
        </p>
      </div>
    </div>
    <div class="tip">
      <Icon name="identify" />
      <div>
        <h2>Changes are instant</h2>
        <p class="muted">
          Everything you change is written to the keyboard immediately and kept after unplugging.
          Use <em>Settings → Backup</em> to save a copy of your setup.
        </p>
      </div>
    </div>
  </div>
</section>

<style>
  .connect {
    display: grid;
    gap: 2rem;
    max-width: 1120px;
    margin: 1.5rem auto 0;
  }

  .hero {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr);
    align-items: center;
    gap: 2.5rem;
  }

  h1 {
    font-size: clamp(2rem, 4vw, 2.8rem);
    letter-spacing: -0.02em;
    margin-bottom: 0.75rem;
  }

  .lead {
    color: var(--muted);
    font-size: 1.06rem;
    max-width: 52ch;
  }

  .actions,
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
  }

  .actions {
    margin: 1.5rem 0 0.75rem;
  }

  .row code {
    white-space: nowrap;
  }

  .waiting {
    margin: 0;
  }

  .notice {
    margin-top: 1.25rem;
    padding: 1rem 1.1rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface);
  }

  .showcase {
    min-width: 0;
    filter: drop-shadow(0 30px 50px rgb(0 0 0 / 0.35));
  }

  .tips {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 1rem;
  }

  .tip {
    display: flex;
    gap: 0.8rem;
    padding: 1rem 1.1rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }

  .tip > :global(.icon) {
    margin-top: 0.15rem;
    color: var(--accent);
  }

  .tip h2 {
    font-size: 0.98rem;
    margin-bottom: 0.3rem;
  }

  .tip p {
    margin: 0;
    font-size: 0.9rem;
  }

  @media (max-width: 900px) {
    .hero {
      grid-template-columns: minmax(0, 1fr);
      gap: 1.5rem;
    }
  }
</style>
