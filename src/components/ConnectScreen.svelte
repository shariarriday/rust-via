<script lang="ts">
  import Icon from './common/Icon.svelte';
  import KeyboardView from './keyboard/KeyboardView.svelte';
  import KeyCap from './keyboard/KeyCap.svelte';
  import { NUT65_DEFINITION } from '$lib/definition/builtin';
  import { resolveLayout } from '$lib/definition/layout';
  import { createDemoKeyboard } from '$lib/device/demo';
  import { requestViaDevice } from '$lib/hid/webhid';
  import { previewKeyColor, type LightingPreview } from '$lib/lighting/preview';
  import type { InstallPrompt } from '$lib/state/install.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import { errorMessage } from '$lib/utils/async';
  import { readJsonFile } from '$lib/utils/files';
  import { formatHex } from '$lib/utils/hex';

  interface Props {
    controller: KeyboardController;
    hid: HID | null;
    install: InstallPrompt;
  }

  let { controller, hid, install }: Props = $props();
  let requestError = $state('');
  let definitionError = $state('');

  const connection = $derived(controller.connection);
  const busy = $derived(connection.status === 'connecting');

  // A slowly cycling rainbow, for the illustration.
  const SHOWCASE: LightingPreview = {
    effectName: 'Cycle Left Right',
    pattern: 'rainbow',
    animation: 'rainbow',
    hue: 0,
    saturation: 230,
    intensity: 0.75,
    period: 14,
  };
  const showcase = resolveLayout(NUT65_DEFINITION.keys);
  const LIGHT_BAR = 'linear-gradient(90deg, #ff5f7e, #ffb457, #3fe0b0, #6f8cff, #ff5f7e)';

  async function connect() {
    if (!hid) return;
    requestError = '';
    try {
      const device = await requestViaDevice(hid);
      if (device) await controller.connect(device);
    } catch (error) {
      requestError = errorMessage(error);
    }
  }

  function tryDemo() {
    requestError = '';
    void controller.connect(createDemoKeyboard(), { demo: true });
  }

  async function loadDefinition(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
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
      <p class="eyebrow">Local · Private · Works offline</p>
      <h1>Configure your NUT65</h1>
      <p class="lead">
        Remap keys, edit layers and macros, tune the RGB lighting and test switches. Everything runs
        in your browser and talks to the keyboard directly over USB.
      </p>

      {#if connection.status === 'needs-definition'}
        <div class="notice" role="status">
          <h2>Unknown keyboard</h2>
          <p>
            <strong>{connection.productName || 'This keyboard'}</strong>
            (<code>{formatHex(connection.vendorId)}:{formatHex(connection.productId)}</code>) has no
            built-in definition. Load its VIA definition JSON to continue.
          </p>
          <div class="row">
            <label class="btn btn-primary file-button">
              Load VIA definition…
              <input type="file" accept=".json,application/json" onchange={loadDefinition} />
            </label>
            <button class="btn btn-ghost" onclick={() => controller.disconnect()}>Cancel</button>
          </div>
          {#if definitionError}<p class="error-text" role="alert">{definitionError}</p>{/if}
        </div>
      {:else}
        <div class="actions">
          {#if hid}
            <button class="btn btn-primary btn-lg" onclick={connect} disabled={busy}>
              <Icon name="plug" />
              {busy ? 'Connecting…' : 'Connect keyboard'}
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
        {#if requestError}<p class="error-text" role="alert">{requestError}</p>{/if}

        {#if !hid}
          <div class="notice" role="note">
            <h2>This browser cannot talk to keyboards</h2>
            <p>
              Keyboard access uses WebHID, which is available in <strong>Chrome</strong>,
              <strong>Edge</strong>, <strong>Opera</strong> and <strong>Brave</strong> on desktop. Open
              this page in one of them. You can still explore the app in demo mode.
            </p>
          </div>
        {/if}
      {/if}
    </div>

    <div class="showcase">
      <KeyboardView
        layout={showcase}
        decorative
        maxUnit={34}
        animation="rainbow"
        period={SHOWCASE.period}
        lightBar={LIGHT_BAR}
      >
        {#snippet key(k, box)}
          <KeyCap {box} main="" glow={previewKeyColor(SHOWCASE, k, showcase.width)} />
        {/snippet}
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
        <h2>Keyboard not listed?</h2>
        <p class="muted">
          Close VIA, Vial or the vendor's software (only one app can use the keyboard at a time),
          then reconnect. On Linux, install the udev rule from the README.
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
    {#if !install.installed}
      <div class="tip">
        <Icon name="install" />
        <div>
          <h2>Install it as an app</h2>
          <p class="muted">
            {#if install.available}
              Use <strong>Install app</strong> at the top right to get a desktop app that opens in its
              own window and works offline.
            {:else}
              In Chrome or Edge, use the install icon in the address bar to get a desktop app that
              opens in its own window and works offline.
            {/if}
          </p>
        </div>
      </div>
    {/if}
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
    gap: 0.6rem;
  }

  .actions {
    margin: 1.5rem 0 0.75rem;
  }

  .notice {
    margin-top: 1.25rem;
    padding: 1rem 1.1rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface);
  }

  .file-button {
    position: relative;
    overflow: hidden;
  }

  .file-button input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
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
