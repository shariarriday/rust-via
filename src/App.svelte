<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import AppHeader from './components/AppHeader.svelte';
  import ConnectScreen from './components/ConnectScreen.svelte';
  import ResetCard from './components/ResetCard.svelte';
  import WelcomeCard from './components/WelcomeCard.svelte';
  import Workspace from './components/Workspace.svelte';
  import ConfirmDialog from './components/common/ConfirmDialog.svelte';
  import Toasts from './components/common/Toasts.svelte';
  import ImportOffer from './components/profiles/ImportOffer.svelte';
  import { BUILTIN_DEFINITIONS } from '$lib/definition/builtin';
  import { DefinitionRegistry } from '$lib/definition/registry';
  import {
    isSameKeyboard,
    tauriNative,
    type KeyboardRefusal,
    type Native,
    type NativeKeyboardInfo,
  } from '$lib/native';
  import { NativeKeyboard } from '$lib/native/keyboard';
  import { DemoPlugins } from '$lib/plugins/demo';
  import { AppStore } from '$lib/state/app.svelte';
  import { ConfirmStore } from '$lib/state/confirm.svelte';
  import { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import { LegendsStore } from '$lib/state/legends.svelte';
  import { LostKeysStore } from '$lib/state/lost-keys.svelte';
  import { PluginsStore } from '$lib/state/plugins.svelte';
  import { ProfilesStore } from '$lib/state/profiles.svelte';
  import { RestorePointsStore } from '$lib/state/restore-points.svelte';
  import { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';
  import { zoomKey } from '$lib/app/zoom';
  import { isOnText } from '$lib/utils/text-menu';
  import { browserStorage } from '$lib/utils/storage';

  interface Props {
    /** The desktop app's Rust core; injectable for tests. `null` in a plain browser. */
    native?: Native | null;
  }

  let { native = tauriNative() }: Props = $props();

  const toasts = new ToastStore();
  const confirm = new ConfirmStore();
  const registry = new DefinitionRegistry(browserStorage(), BUILTIN_DEFINITIONS);
  const legends = untrack(() => new LegendsStore(native, browserStorage()));
  const controller = new KeyboardController({
    registry,
    notify: toasts.push,
    legends: legends.shown,
    storage: browserStorage(),
  });
  // Lives as long as the app, so that edits can be undone after switching tabs.
  const profiles = untrack(() => native && new ProfilesStore(native, toasts.push));
  const nativePlugins = untrack(() => native && new PluginsStore(native));
  const restorePoints: RestorePointsStore | null = untrack(
    () => native && new RestorePointsStore({ controller, native }, confirm.ask, () => lostKeys),
  );
  const lostKeys: LostKeysStore | null = untrack(
    () =>
      native &&
      restorePoints &&
      new LostKeysStore({
        controller,
        native,
        restorePoints,
        toasts,
        storage: browserStorage(),
      }),
  );
  const app = untrack(
    () =>
      native &&
      profiles &&
      new AppStore({
        native,
        profiles,
        legends,
        controller,
        toasts,
        confirm,
        storage: browserStorage(),
      }),
  );
  const demoPlugins = new PluginsStore(new DemoPlugins());
  const plugins = $derived(controller.isDemo || !nativePlugins ? demoPlugins : nativePlugins);

  // Profiles rest while this window is in front, putting the keyboard's own
  // lighting back: show that, not a profile's lighting read earlier. While every
  // light is off, the keyboard tells "off" instead, until they are back on.
  const ownLighting = $derived(
    (profiles?.status?.resting ?? false) && !(nativePlugins?.lights.off ?? false),
  );
  $effect(() => {
    if (ownLighting && controller.connection.status === 'ready') {
      untrack(() => void controller.refreshMenuValues());
    }
  });
  // A firmware update may have reset the keyboard while it was away.
  $effect(() => void lostKeys?.follow());
  // Whichever tab it is by now. Told once for each reason, as it is tried again and again.
  $effect(() => {
    const problem = profiles?.problem;
    if (problem) {
      untrack(() => toasts.push('error', `Could not save hotkeys and profiles: ${problem}`));
    }
  });
  // The tray has to know, as quitting there must not lose edits without a word.
  $effect(() => {
    if (app) void native?.noteUnsaved(app.unsaved);
  });

  /** The keyboard plugged in right now, as reported by the Rust core. */
  let plugged = $state.raw<NativeKeyboardInfo | null>(null);
  let keyboards = $state.raw<NativeKeyboardInfo[]>([]);
  /** Why a keyboard that is there cannot be used, if so. */
  let refusal = $state.raw<KeyboardRefusal | null>(null);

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
    if (isSameKeyboard(info, before)) return;
    if (before) await controller.handleDeviceRemoved(before, { replaced: info !== null });
    if (info && !controller.isDemo) connect(info);
  }

  onMount(() => {
    const stops: (() => void)[] = [];
    const follow = (what: string, started: Promise<() => void>) =>
      started
        .then((stop) => void stops.push(stop))
        .catch((error) => toasts.push('error', `Could not load ${what}: ${errorMessage(error)}`));

    void legends.refresh();
    void follow('the demo', demoPlugins.load());
    if (native && profiles && nativePlugins && restorePoints && app) {
      void follow('what starts at login', app.load());
      void follow(
        'the keyboard',
        native.onKeyboardChanged((info) => void onKeyboard(info)),
      );
      void follow(
        'the keyboards',
        native.onKeyboardsChanged((all) => (keyboards = all)),
      );
      void follow(
        'the keyboards',
        native.onKeyboardRefused((change) => (refusal = change)),
      );
      void native.refusedKeyboard().then((now) => (refusal = now));
      void native.keyboards().then((all) => (keyboards = all));
      void native.keyboard().then((info) => !plugged && void onKeyboard(info));
      void follow('profiles', profiles.load());
      void follow('plugins', nativePlugins.load());
      stops.push(restorePoints.watch());
    }

    return () => {
      for (const stop of stops) stop();
      void controller.disconnect();
    };
  });
</script>

<!-- Saves edits before the keys show a profile again: later it would make them flicker. -->
<svelte:window
  onblur={() => {
    void controller.flushPendingWrites();
    profiles?.lookAway();
  }}
  onfocus={() => void legends.refresh()}
  onkeydown={(event) => {
    // Whoever records keys for a hotkey has taken them. A browser does this by itself.
    const key = app && !event.defaultPrevented && zoomKey(event);
    if (!key) return;
    event.preventDefault();
    app.zoom(key);
  }}
  oncontextmenu={(event) => {
    // The web view's own menu can load the page anew, which would lose edits.
    if (native && !isOnText(event)) event.preventDefault();
  }}
/>

<div class="app">
  <AppHeader {controller} {plugins} {toasts} {keyboards} {plugged} onchoose={choose} />
  <main>
    {#if app?.welcome}<WelcomeCard {app} />{/if}
    {#if lostKeys?.offer}<ResetCard store={lostKeys} offer={lostKeys.offer} {controller} />{/if}
    {#snippet connectScreen()}
      <ConnectScreen
        {controller}
        desktop={native !== null}
        {plugged}
        {refusal}
        onconnect={connect}
        onopen={app ? (page) => void app.open(page) : undefined}
      />
    {/snippet}
    <!-- Hotkeys, profiles and live lights need no keyboard. A browser has only the demo. -->
    {#if native || controller.ready}
      <Workspace
        {controller}
        {toasts}
        {confirm}
        {registry}
        {profiles}
        {plugins}
        {native}
        {app}
        {restorePoints}
        shown={app?.shown}
        connect={connectScreen}
      />
    {:else}
      {@render connectScreen()}
    {/if}
  </main>
  <footer class="muted">
    Keyboard edits are stored on the keyboard. Profiles, hotkeys and live lights stay on this
    computer.
  </footer>
</div>

<Toasts store={toasts} />
<!-- Not in its tab, which goes away while the window is closed. -->
{#if profiles?.offered}
  <ImportOffer store={profiles} offer={profiles.offered} {plugins} {toasts} />
{/if}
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
