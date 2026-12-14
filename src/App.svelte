<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from './components/AppHeader.svelte';
  import ConnectScreen from './components/ConnectScreen.svelte';
  import Workspace from './components/Workspace.svelte';
  import ConfirmDialog from './components/common/ConfirmDialog.svelte';
  import Toasts from './components/common/Toasts.svelte';
  import { BUILTIN_DEFINITIONS } from '$lib/definition/builtin';
  import { DefinitionRegistry } from '$lib/definition/registry';
  import {
    getAuthorizedViaDevices,
    getWebHid,
    hasViaInterface,
    WebHidDevice,
  } from '$lib/hid/webhid';
  import { browserStorage } from '$lib/pwa';
  import { ConfirmStore } from '$lib/state/confirm.svelte';
  import { InstallPrompt } from '$lib/state/install.svelte';
  import { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    /** WebHID entry point; injectable for tests. `null` when unsupported. */
    hid?: HID | null;
    /** Offers installing the app; injectable for tests. */
    install?: InstallPrompt;
  }

  let { hid = getWebHid(), install = new InstallPrompt() }: Props = $props();

  const toasts = new ToastStore();
  const confirm = new ConfirmStore();
  const registry = new DefinitionRegistry(browserStorage(), BUILTIN_DEFINITIONS);
  const controller = new KeyboardController({ registry, notify: toasts.push });

  onMount(() => {
    const webHid = hid;
    if (!webHid) return;

    // Reconnect automatically when an authorised keyboard is plugged in.
    const onConnect = (event: HIDConnectionEvent) => {
      if (controller.connection.status === 'disconnected' && hasViaInterface(event.device)) {
        void controller.connect(new WebHidDevice(event.device));
      }
    };
    const onDisconnect = (event: HIDConnectionEvent) => {
      void controller.handleDeviceRemoved(event.device);
    };
    webHid.addEventListener('connect', onConnect);
    webHid.addEventListener('disconnect', onDisconnect);

    // Connect straight away if the user already granted access to one keyboard.
    void getAuthorizedViaDevices(webHid)
      .then(async (devices) => {
        const [only] = devices;
        if (devices.length === 1 && only && controller.connection.status === 'disconnected') {
          await controller.connect(only);
        }
      })
      .catch(() => undefined);

    return () => {
      webHid.removeEventListener('connect', onConnect);
      webHid.removeEventListener('disconnect', onDisconnect);
      void controller.disconnect();
    };
  });
</script>

<div class="app">
  <AppHeader {controller} {toasts} {install} />
  <main>
    {#if controller.connection.status === 'ready'}
      <Workspace {controller} {toasts} {confirm} {registry} />
    {:else}
      <ConnectScreen {controller} {hid} {install} />
    {/if}
  </main>
  <footer class="muted">
    Runs entirely in your browser. Nothing is uploaded; settings are stored on the keyboard.
  </footer>
</div>

<Toasts store={toasts} />
<ConfirmDialog store={confirm} />

<style>
  .app {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
  }

  main {
    flex: 1;
    width: 100%;
    max-width: 1240px;
    margin: 0 auto;
    padding: 1.5rem 1.25rem 2rem;
  }

  footer {
    text-align: center;
    font-size: 0.82rem;
    padding: 1rem;
  }
</style>
