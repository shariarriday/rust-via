<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import AppHeader from './components/AppHeader.svelte';
  import ConnectScreen from './components/ConnectScreen.svelte';
  import Workspace from './components/Workspace.svelte';
  import ConfirmDialog from './components/common/ConfirmDialog.svelte';
  import Toasts from './components/common/Toasts.svelte';
  import { BUILTIN_DEFINITIONS } from '$lib/definition/builtin';
  import { DefinitionRegistry } from '$lib/definition/registry';
  import { tauriNative, type Native, type NativeKeyboardInfo } from '$lib/native';
  import { NativeKeyboard } from '$lib/native/keyboard';
  import { DemoPlugins } from '$lib/plugins/demo';
  import { ConfirmStore } from '$lib/state/confirm.svelte';
  import { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import { PluginsStore } from '$lib/state/plugins.svelte';
  import { ProfilesStore } from '$lib/state/profiles.svelte';
  import { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';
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
  // Lives as long as the app, so unsaved profile edits survive switching tabs.
  const profiles = untrack(() => native && new ProfilesStore(native));
  const nativePlugins = untrack(() => native && new PluginsStore(native));
  const demoPlugins = new PluginsStore(new DemoPlugins());
  const plugins = $derived(controller.isDemo || !nativePlugins ? demoPlugins : nativePlugins);

  // Profiles rest while this window is in front, putting the keyboard's own
  // lighting back: show that, not a profile's lighting read earlier.
  $effect(() => {
    if (profiles?.status?.resting && controller.connection.status === 'ready') {
      untrack(() => void controller.refreshMenuValues());
    }
  });
  /** The keyboard plugged in right now, as reported by the Rust core. */
  let plugged = $state.raw<NativeKeyboardInfo | null>(null);
  let keyboards = $state.raw<NativeKeyboardInfo[]>([]);

  function connect(info: NativeKeyboardInfo) {
    if (native) void controller.connect(new NativeKeyboard(native, info));
  }

  async function choose(info: NativeKeyboardInfo) {
    await controller.flushPendingWrites();
    await native?.chooseKeyboard(info);
  }

  /** The core uses another keyboard now, or none. */
  async function onKeyboard(info: NativeKeyboardInfo | null) {
    const before = plugged;
    plugged = info;
    if (info?.path === before?.path) return;
    if (before) await controller.handleDeviceRemoved(before, { replaced: info !== null });
    if (info && !controller.isDemo) connect(info);
  }

  onMount(() => {
    const stops: (() => void)[] = [];
    const follow = (what: string, started: Promise<() => void>) =>
      started
        .then((stop) => void stops.push(stop))
        .catch((error) => toasts.push('error', `Could not load ${what}: ${errorMessage(error)}`));

    void follow('the demo', demoPlugins.load());
    if (native && profiles && nativePlugins) {
      void follow(
        'the keyboard',
        native.onKeyboardChanged((info) => void onKeyboard(info)),
      );
      void follow(
        'the keyboards',
        native.onKeyboardsChanged((all) => (keyboards = all)),
      );
      void native.keyboards().then((all) => (keyboards = all));
      void native.keyboard().then((info) => !plugged && void onKeyboard(info));
      void follow('profiles', profiles.load());
      void follow('plugins', nativePlugins.load());
    }

    return () => {
      for (const stop of stops) stop();
      void controller.disconnect();
    };
  });
</script>

<div class="app">
  <AppHeader {controller} {plugins} {toasts} {keyboards} {plugged} onchoose={choose} />
  <main>
    {#if controller.connection.status === 'ready'}
      <Workspace {controller} {toasts} {confirm} {registry} {profiles} {plugins} {native} />
    {:else}
      <ConnectScreen {controller} desktop={native !== null} {plugged} onconnect={connect} />
    {/if}
  </main>
  <footer class="muted">
    Keyboard edits are stored on the keyboard. Profiles, hotkeys and plugins stay on this computer.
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
