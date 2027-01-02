<script lang="ts">
  import { tick, untrack, type Snippet } from 'svelte';
  import Icon, { type IconName } from './common/Icon.svelte';
  import HotkeysTab from './hotkeys/HotkeysTab.svelte';
  import KeymapTab from './keymap/KeymapTab.svelte';
  import LightingTab from './lighting/LightingTab.svelte';
  import MacrosTab from './macros/MacrosTab.svelte';
  import PluginsTab from './plugins/PluginsTab.svelte';
  import ProfilesTab from './profiles/ProfilesTab.svelte';
  import KeyTesterTab from './tester/KeyTesterTab.svelte';
  import SettingsTab from './settings/SettingsTab.svelte';
  import { musicKeys } from '$lib/device/light-bar';
  import type { Native } from '$lib/native';
  import type { DefinitionRegistry } from '$lib/definition/registry';
  import type { Profile } from '$lib/profiles/model';
  import type { AppStore } from '$lib/state/app.svelte';
  import type { ConfirmStore } from '$lib/state/confirm.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { Entry } from '$lib/state/matters.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { RestorePointsStore } from '$lib/state/restore-points.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    controller: KeyboardController;
    toasts: ToastStore;
    confirm: ConfirmStore;
    registry: DefinitionRegistry;
    /** Per-app profiles and hotkeys; only the desktop app has them. */
    profiles: ProfilesStore | null;
    plugins: PluginsStore;
    /** The desktop app's core. */
    native: Native | null;
    app: AppStore | null;
    restorePoints: RestorePointsStore | null;
    /** The window is open. While it is not, the tabs are not there, and so nothing in them works. */
    shown?: boolean;
    /** Takes the place of the tabs that need a keyboard while there is none. */
    connect: Snippet;
  }

  let {
    controller,
    toasts,
    confirm,
    registry,
    profiles,
    plugins,
    native,
    app,
    restorePoints,
    shown = true,
    connect,
  }: Props = $props();

  type TabId =
    | 'connect'
    | 'keymap'
    | 'lighting'
    | 'plugins'
    | 'macros'
    | 'hotkeys'
    | 'profiles'
    | 'tester'
    | 'settings';

  const ICONS: Record<TabId, IconName> = {
    connect: 'plug',
    keymap: 'keyboard',
    lighting: 'lighting',
    plugins: 'plugins',
    macros: 'macros',
    hotkeys: 'hotkeys',
    profiles: 'profiles',
    tester: 'tester',
    settings: 'settings',
  };

  const { ready } = $derived(controller);
  const tabs = $derived(
    [
      { id: 'connect', label: 'Connect', visible: !ready },
      { id: 'keymap', label: 'Keymap', visible: ready },
      {
        id: 'lighting',
        label: 'Lighting',
        visible: ready && (controller.definition?.menus.length ?? 0) > 0,
      },
      { id: 'plugins', label: 'Live lights', visible: true },
      {
        id: 'macros',
        label: 'Keyboard macros',
        visible: ready && (controller.info?.macroCount ?? 0) > 0,
      },
      { id: 'hotkeys', label: 'Hotkeys', visible: profiles !== null },
      { id: 'profiles', label: 'Profiles', visible: profiles !== null },
      { id: 'tester', label: 'Key tester', visible: ready },
      { id: 'settings', label: 'Settings', visible: true },
    ].filter((tab) => tab.visible) as { id: TabId; label: string }[],
  );

  /** Everything else saves itself. */
  const unsaved = (tab: TabId) => tab === 'macros' && controller.macroDraft !== null;

  // Kept while the keyboard is away, so its tab is back when the keyboard is.
  let active = $state<TabId>('keymap');
  /** The profile whose hotkeys are shown; null for all of them. */
  let hotkeysOf = $state.raw<Profile | null>(null);
  /** What the Hotkeys tab goes to when it opens. */
  let entry = $state.raw<Entry | null>(null);
  /** The Key tester has the keys to itself. */
  let testing = $state(false);

  function open(tab: TabId, profile: Profile | null = null) {
    active = tab;
    hotkeysOf = profile;
    entry = null;
    testing = false;
  }

  function onClick(event: MouseEvent, tab: TabId) {
    open(tab);
    // Whoever gets there with the keys needs them to get on, and starts the test by themselves.
    testing = tab === 'tester' && event.detail > 0;
  }

  function showEntry(one: Entry) {
    open('hotkeys');
    entry = one;
  }

  function showProfile(profile: Profile) {
    if (profiles) profiles.selected = profiles.profiles.indexOf(profile);
    void goTo('profiles');
  }

  /** Goes to another tab from a button in this one. */
  async function goTo(tab: TabId, profile: Profile | null = null) {
    open(tab, profile);
    await tick();
    // The button that was pressed is gone.
    document.getElementById(`tab-${tab}`)?.focus();
  }

  const barMusic = $derived(
    controller.codec && controller.definition
      ? musicKeys(
          controller.model,
          controller.definition.customKeycodes,
          controller.codec,
          controller.keymap,
        )
      : undefined,
  );
  const current = $derived(tabs.some((tab) => tab.id === active) ? active : tabs[0]!.id);

  let panel = $state<HTMLElement>();
  /** As tall as the tab was, so that the page is still scrolled to the same place later. */
  let height = $state(0);
  $effect.pre(() => {
    if (shown) return;
    height = untrack(() => panel?.offsetHeight ?? 0);
    // Nobody wants to be taken to the same hotkey again, or to come back to keys that do nothing.
    entry = null;
    testing = false;
  });
  let wasClosed = false;
  $effect(() => {
    if (!shown) return;
    // What had the focus is gone.
    if (wasClosed && document.activeElement === document.body)
      document.getElementById(`tab-${untrack(() => current)}`)?.focus({ preventScroll: true });
    return () => (wasClosed = true);
  });

  function onKeydown(event: KeyboardEvent, index: number) {
    const offset = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (!offset) return;
    event.preventDefault();
    const next = tabs[(index + offset + tabs.length) % tabs.length];
    if (!next) return;
    open(next.id);
    document.getElementById(`tab-${next.id}`)?.focus();
  }
</script>

<div class="tabs" role="tablist" aria-label="Sections">
  {#each tabs as tab, index (tab.id)}
    <button
      id="tab-{tab.id}"
      role="tab"
      class="tab"
      class:active={current === tab.id}
      aria-selected={current === tab.id}
      aria-controls="panel-{tab.id}"
      tabindex={current === tab.id ? 0 : -1}
      onclick={(event) => onClick(event, tab.id)}
      onkeydown={(event) => onKeydown(event, index)}
    >
      <Icon name={ICONS[tab.id]} size={17} />
      <span>{tab.label}</span>
      {#if unsaved(tab.id)}
        <span class="unsaved" title="Unsaved changes" aria-hidden="true"></span><span
          class="sr-only"
        >
          (unsaved changes)
        </span>
      {/if}
    </button>
  {/each}
</div>

<div
  id="panel-{current}"
  role="tabpanel"
  aria-labelledby="tab-{current}"
  class="panel"
  bind:this={panel}
  style:min-height={shown ? undefined : `${height}px`}
>
  {#if !shown}
    <!-- Nobody looks. -->
  {:else if current === 'connect'}
    {@render connect()}
  {:else if current === 'keymap'}
    <KeymapTab {controller} {profiles} {plugins} {toasts} {native} />
  {:else if current === 'lighting'}
    <LightingTab {controller} {plugins} {profiles} {toasts} onlivelights={() => goTo('plugins')} />
  {:else if current === 'plugins'}
    <!-- Leaving the demo changes the store: edits of its settings must not end up in the other. -->
    {#key plugins}
      <PluginsTab
        store={plugins}
        {toasts}
        demo={controller.isDemo}
        profiles={controller.isDemo ? null : profiles}
        musicKeys={barMusic}
      />
    {/key}
  {:else if current === 'macros'}
    <MacrosTab {controller} {toasts} {confirm} />
  {:else if current === 'hotkeys' && profiles}
    <HotkeysTab
      store={profiles}
      {plugins}
      {toasts}
      {app}
      {controller}
      bind:only={hotkeysOf}
      {entry}
      onprofile={showProfile}
    />
  {:else if current === 'profiles' && profiles}
    <ProfilesTab
      {controller}
      store={profiles}
      {plugins}
      {toasts}
      onhotkeys={(profile) => goTo('hotkeys', profile)}
      onentry={showEntry}
      onlivelights={() => goTo('plugins')}
    />
  {:else if current === 'tester'}
    <KeyTesterTab {controller} typing={native} bind:testing />
  {:else}
    <SettingsTab
      {controller}
      {toasts}
      {confirm}
      {registry}
      {native}
      {app}
      {profiles}
      {plugins}
      {restorePoints}
    />
  {/if}
</div>

<style>
  .tabs {
    display: flex;
    gap: 0.25rem;
    width: max-content;
    max-width: 100%;
    margin-bottom: 1.4rem;
    padding: 0.3rem;
    border: 1px solid var(--border);
    border-radius: 12px;
    background: var(--surface);
    overflow-x: auto;
  }

  .tab {
    display: inline-flex;
    align-items: center;
    gap: 0.45rem;
    padding: 0.45rem 0.95rem;
    border: none;
    border-radius: 9px;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 0.93rem;
    font-weight: 600;
    cursor: pointer;
    white-space: nowrap;
    transition:
      background-color 120ms ease,
      color 120ms ease;
  }

  .tab:hover {
    color: var(--text);
    background: var(--surface-2);
  }

  .tab.active {
    color: var(--text);
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 45%, transparent);
  }

  .unsaved {
    width: 0.5rem;
    height: 0.5rem;
    border-radius: 50%;
    /* A border, as high contrast modes drop backgrounds. */
    border: 0.25rem solid var(--accent);
  }

  .tab.active :global(.icon) {
    color: var(--accent);
  }
</style>
