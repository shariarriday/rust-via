<script lang="ts">
  import { onMount } from 'svelte';
  import AppHeader from './components/AppHeader.svelte';
  import ConnectScreen from './components/ConnectScreen.svelte';
  import Workspace from './components/Workspace.svelte';
  import ConfirmDialog from './components/common/ConfirmDialog.svelte';
  import Toasts from './components/common/Toasts.svelte';
  import { BUILTIN_DEFINITIONS } from '$lib/definition/builtin';
  import { DefinitionRegistry } from '$lib/definition/registry';
  import { tauriNative, type Native, type NativeKeyboardInfo } from '$lib/native';
  import { NativeKeyboard } from '$lib/native/keyboard';
  import { ConfirmStore } from '$lib/state/confirm.svelte';
  import { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import { ToastStore } from '$lib/state/toasts.svelte';
  import { browserStorage } from '$lib/utils/storage';

  interface Props {
    /** The desktop app's Rust core; injectable for tests. `null` in a plain browser. */
    native?: Native | null;
  }

  let { native = tauriNative() }: Props = $props();

  const toasts = new ToastStore();
  const confirm = new ConfirmStore();
  const registry = new DefinitionRegistry(browserStorage(), BUILTIN_DEFINITIONS);
  const controller = new KeyboardController({ registry, notify: toasts.push });
  /** The keyboard plugged in right now, as reported by the Rust core. */
  let plugged = $state<NativeKeyboardInfo | null>(null);

  function connect(info: NativeKeyboardInfo) {
    if (native) void controller.connect(new NativeKeyboard(native, info));
  }

  onMount(() => {
    const api = native;
    if (!api) return;
    let unsubscribe = () => {};

    const onChange = (info: NativeKeyboardInfo | null) => {
      const removed = plugged;
      plugged = info;
      if (info && controller.connection.status === 'disconnected') connect(info);
      if (!info && removed) void controller.handleDeviceRemoved(removed);
    };
    void api.onKeyboardChanged(onChange).then((stop) => (unsubscribe = stop));
    void api.keyboard().then((info) => info && !plugged && onChange(info));

    return () => {
      unsubscribe();
      void controller.disconnect();
    };
  });
</script>

<div class="app">
  <AppHeader {controller} {toasts} />
  <main>
    {#if controller.connection.status === 'ready'}
      <Workspace {controller} {toasts} {confirm} {registry} {native} />
    {:else}
      <ConnectScreen {controller} desktop={native !== null} {plugged} onconnect={connect} />
    {/if}
  </main>
  <footer class="muted">
    Runs entirely on this computer. Nothing is uploaded; settings are stored on the keyboard.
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
