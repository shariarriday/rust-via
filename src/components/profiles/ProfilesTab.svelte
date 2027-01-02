<script lang="ts">
  import { onMount, tick } from 'svelte';
  import AppField from './AppField.svelte';
  import ImportProfile from './ImportProfile.svelte';
  import Problems from './Problems.svelte';
  import SavedLine from './SavedLine.svelte';
  import Icon from '../common/Icon.svelte';
  import { collectControls } from '$lib/definition/menus';
  import { findLightingControls } from '$lib/lighting/preview';
  import { ownersOf } from '$lib/profiles/adopt';
  import {
    currentLighting,
    describeSettings,
    describeUse,
    screenCommands,
    type Profile,
  } from '$lib/profiles/model';
  import { countHotkeys } from '$lib/profiles/hotkeys';
  import { shareProfile } from '$lib/profiles/share';
  import { deleteAndOffer } from '$lib/state/delete';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { Entry } from '$lib/state/matters.svelte';
  import { occasions } from '$lib/state/occasions';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';
  import { backupFilename, downloadJson } from '$lib/utils/files';

  interface Props {
    controller: KeyboardController;
    store: ProfilesStore;
    plugins: PluginsStore;
    toasts: ToastStore;
    /** Shows the hotkeys of a profile in the Hotkeys tab. */
    onhotkeys: (profile: Profile) => void;
    /** Shows something there that is not at work. */
    onentry: (entry: Entry) => void;
    /** Shows the Live lights tab. */
    onlivelights: () => void;
  }

  let { controller, store, plugins, toasts, onhotkeys, onentry, onlivelights }: Props = $props();
  const lighting = $derived(
    findLightingControls(collectControls(controller.definition?.menus ?? [])),
  );
  const lightingNow = $derived(currentLighting(lighting, controller.menuValues));
  /** The keyboard's settings that show one colour; null when it cannot follow the screen. */
  const colourCommands = $derived(screenCommands(lighting));
  /** Recently used apps that have no profile yet for all their windows. */
  const suggestions = $derived(
    (store.status?.recentApps ?? [])
      .filter((app) => !ownersOf(app, [], store.profiles).length)
      .slice(0, 6),
  );

  const forApp = $derived(store.status?.app ? ` for ${store.status.app}` : '');
  const following = $derived(store.status?.screen ? ', following the screen' : '');
  const scene = $derived(store.status?.scene ? `, with the scene ${store.status.scene}` : '');
  /** Why the selected profile is not at work, if so. */
  const matter = $derived(store.current && store.matters.of(store.current));
  /** The profile used for every app without one of its own. */
  const general = $derived(store.profiles.find((p) => !p.apps.length && !store.matters.of(p)));
  let appField = $state<HTMLFormElement>();
  let list = $state<HTMLElement>();

  const references = $derived(store.references(plugins.plugins));
  const LIGHT = { color: '#ffffff', only: true };

  onMount(() => void store.loadComputer());

  /** Copies the lighting of a scene: the profile keeps it when the scene changes. */
  function takeScene(select: HTMLSelectElement) {
    const scene = store.scenes[Number(select.value)];
    if (scene) store.setLighting(structuredClone(scene.lighting));
    select.value = '';
  }

  async function setPaused(box: HTMLInputElement) {
    try {
      await store.setPaused(box.checked);
    } catch (error) {
      box.checked = store.status?.paused ?? false;
      toasts.push('error', errorMessage(error));
    }
  }

  async function stayWith(select: HTMLSelectElement) {
    try {
      await store.stayWith(select.value || null);
    } catch (error) {
      toasts.push('error', errorMessage(error));
    }
  }

  function exportProfile() {
    const { macros, scenes } = store;
    // Whoever gets it could not finish what only the user knows.
    const isWorking = (one: object) => !store.matters.of(one as Entry);
    const bindings = store.current!.bindings.filter(isWorking);
    const profile = { ...store.current!, bindings };
    downloadJson(backupFilename(profile.name), shareProfile({ profile, macros, scenes }));
    toasts.push(
      'info',
      'The file holds what these hotkeys type, run and open, word for word. Look it over before you pass it on.',
      7000,
    );
  }

  const removeProfile = (name: string) =>
    deleteAndOffer(store, toasts, {
      said: `Deleted the profile “${name || 'Unnamed'}”.`,
      change: () => store.removeProfile(store.selected),
      show: () => list?.querySelector<HTMLElement>('[aria-current="true"]')?.focus(),
    });

  /** Shows a profile that is not at work, at what most of them lack. */
  async function show(profile: Profile) {
    store.selected = store.profiles.indexOf(profile);
    await tick();
    appField?.querySelector('input')?.focus();
  }

  /** What was typed last and cannot be added. */
  let refused = $state.raw({ text: '', why: '' });
  const whyNot = (text: string) => (text && text === refused.text ? refused.why : '');

  function addApp() {
    const { app } = store.draft;
    refused = { text: app, why: store.addApp(app) ?? '' };
    if (!refused.why) store.draft = { ...store.draft, app: '' };
  }

  function addWords() {
    const { words } = store.draft;
    refused = { text: words, why: store.addTitleWords(words) ?? '' };
    if (!refused.why) store.draft = { ...store.draft, words: '' };
  }

  const submit = (add: () => void) => (event: SubmitEvent) => {
    event.preventDefault();
    add();
  };

  /** What was typed beside a button counts without it, unless it may be half of something. */
  const leave =
    (add: () => void, isWhole = () => true) =>
    ({ currentTarget, relatedTarget }: FocusEvent & { currentTarget: HTMLElement }) => {
      const stays = relatedTarget instanceof Node && currentTarget.contains(relatedTarget);
      if (!stays && document.hasFocus() && isWhole()) add();
    };
</script>

{#snippet chips(names: string[])}
  <div class="chip-tabs">
    {#each names as name, index (index)}
      <span class="chip app">
        {name}
        <button aria-label="Remove {name}" onclick={() => names.splice(index, 1)}>×</button>
      </span>
    {/each}
  </div>
{/snippet}

{#if store.loaded}
  <div {@attach occasions(store)}>
    <section class="card">
      <div class="card-head">
        <h2><Icon name="profiles" /> Per-app profiles</h2>
        <label class="check pause">
          <input
            type="checkbox"
            checked={store.status?.paused ?? false}
            onchange={(event) => setPaused(event.currentTarget)}
          />
          Pause
        </label>
        <p>
          Change what keys do and how the keyboard lights up, depending on the app in front.
          Profiles keep working in the background while this window is closed.
        </p>
      </div>
      <p class="now" role="status">
        {#if store.status?.paused}
          Paused: keys and lighting are left as they are.
        {:else if store.status?.resting}
          Resting while this window is in front, so keys can be recorded and lighting edited.
        {:else}
          {store.status?.pinned ? 'Staying with' : 'Using'}
          <strong>{store.status?.profile ?? 'no profile'}</strong>{forApp}{following}{scene}.
          {#if store.status?.onlyOwnHotkeys}Only its own hotkeys work now.{/if}
        {/if}
      </p>
      {#if store.profiles.length > 1 && !store.status?.paused}
        <label class="check stay">
          Use
          <select
            value={store.status?.pinned ? store.status.profile : ''}
            onchange={(event) => stayWith(event.currentTarget)}
          >
            <option value="">the profile of the app in front</option>
            {#each store.working as profile, index (index)}
              <option value={profile.name}>always {profile.name}</option>
            {/each}
          </select>
        </label>
      {/if}
      <Problems {store} />
    </section>

    <div class="layout">
      <nav class="card list" aria-label="Profiles" bind:this={list}>
        {#each store.profiles as profile, index (index)}
          <button
            class="item"
            class:active={index === store.selected}
            aria-current={index === store.selected}
            onclick={() => (store.selected = index)}
          >
            <span class="name">{profile.name || 'Unnamed'}</span>
            <span class="muted small">
              {store.matters.of(profile) ? 'Not active' : describeUse(profile)}
            </span>
          </button>
        {/each}
        <button class="btn btn-sm" onclick={() => store.addProfile()}>New profile</button>
        <ImportProfile {store} {references} {toasts} />
        {#if suggestions.length}
          <p class="muted small">Recent apps</p>
          <div class="chip-tabs">
            {#each suggestions as app (app)}
              <button
                class="chip"
                title="New profile for {app}"
                onclick={() => store.addProfile(app)}
              >
                + {app}
              </button>
            {/each}
          </div>
        {/if}
      </nav>

      {#if store.current}
        {@const profile = store.current}
        <section class="card editor" aria-label="Profile settings">
          <div class="row">
            <label class="grow">
              <span class="label">Name</span>
              <input
                type="text"
                value={profile.name}
                oninput={(event) => store.renameProfile(profile, event.currentTarget.value)}
              />
            </label>
            <button class="btn btn-ghost btn-sm" onclick={exportProfile}> Export… </button>
            <button class="btn btn-ghost btn-sm" onclick={() => removeProfile(profile.name)}>
              Delete profile
            </button>
          </div>

          <h3>Apps</h3>
          {#if matter && !matter.unfinished}
            <p class="error-text">Not active: {matter.text}.</p>
          {/if}
          {#if profile.apps.length}
            {@render chips(profile.apps)}
          {:else if profile === general}
            <p class="muted">No apps: the default profile, used for every other app.</p>
          {:else}
            <p class="error-text">
              Add the apps this profile is for: only one profile can have none.
            </p>
          {/if}
          <form
            class="row"
            data-form
            onsubmit={submit(addApp)}
            onfocusout={leave(addApp, () => store.knowsApp(store.draft.app))}
            bind:this={appField}
          >
            <AppField
              bind:value={() => store.draft.app, (app) => (store.draft = { ...store.draft, app })}
              apps={store.apps}
              fills="program"
              recent={store.status?.recentApps}
              aria-label="App to add"
              placeholder="App or program, e.g. Word or code.exe"
            />
            <button class="btn btn-sm" type="submit" disabled={!store.draft.app.trim()}>
              Add app
            </button>
          </form>
          <p class="error-text" role="status">{whyNot(store.draft.app)}</p>

          {#if profile.apps.length || profile.titleWords.length}
            <h3>Title of the window</h3>
            {@render chips(profile.titleWords)}
            <p class="muted small">
              {#if profile.titleWords.length}
                Used while one of these is in the title, and then goes before the profile for the
                whole app. Titles are compared and forgotten: they are never kept or passed on.
              {:else}
                Every window. To have a profile for one website or project only, add words from its
                title, such as YouTube.
              {/if}
            </p>
            <form class="row" data-form onsubmit={submit(addWords)} onfocusout={leave(addWords)}>
              <input
                type="text"
                class="grow"
                placeholder="Words in the title, e.g. YouTube"
                aria-label="Words in the title"
                bind:value={
                  () => store.draft.words, (words) => (store.draft = { ...store.draft, words })
                }
              />
              <button class="btn btn-sm" type="submit" disabled={!store.draft.words.trim()}>
                Add words
              </button>
            </form>
            <p class="error-text" role="status">{whyNot(store.draft.words)}</p>
          {/if}

          <h3>Hotkeys</h3>
          <p class="beside">
            {countHotkeys(profile.bindings)}
            <button class="btn btn-sm" onclick={() => onhotkeys(profile)}>
              {profile.bindings.length ? 'Show them' : 'Add some'} in the Hotkeys tab
            </button>
          </p>
          {#if profile.apps.length}
            <div class="row">
              <label class="check">
                <input type="checkbox" bind:checked={profile.onlyOwnHotkeys} />
                Only this profile's hotkeys
              </label>
            </div>
            <p class="muted small">
              {#if profile.onlyOwnHotkeys}
                The default profile's hotkeys and your text shortcuts rest here. The default's
                lighting still applies, and automations go on.
              {:else}
                The default profile's hotkeys and your text shortcuts work here, too. Tick this for
                a game or a remote desktop, to keep them out of the way.
              {/if}
            </p>
          {/if}
          {#if plugins.lights.singleKeys || profile.hotkeyLight}
            <div class="row">
              <label class="check">
                <input
                  type="checkbox"
                  checked={profile.hotkeyLight !== null}
                  onchange={(event) =>
                    (profile.hotkeyLight = event.currentTarget.checked ? { ...LIGHT } : null)}
                />
                Light the keys that have hotkeys
              </label>
              {#if profile.hotkeyLight}
                <input
                  type="color"
                  aria-label="Colour of keys with hotkeys"
                  bind:value={profile.hotkeyLight.color}
                />
                <label class="check">
                  <input type="checkbox" bind:checked={profile.hotkeyLight.only} />
                  Keep the others dark
                </label>
              {/if}
            </div>
          {/if}

          <h3>Lighting</h3>
          <label class="check">
            <input
              type="checkbox"
              checked={profile.matchScreen}
              disabled={!colourCommands && !profile.matchScreen}
              onchange={(event) =>
                store.setMatchScreen(event.currentTarget.checked, colourCommands)}
            />
            Match the screen's colour
          </label>
          {#if !controller.ready}
            {#if !profile.matchScreen}
              <p class="muted small">Connect a keyboard to turn this on.</p>
            {/if}
          {:else if !colourCommands}
            <p class="muted small">
              This keyboard's lighting has no colour to follow the screen with.
            </p>
          {/if}
          {#if profile.matchScreen}
            <p class="beside muted small">
              {store.ownWay
                ? 'Profiles follow the screen in their own way for now.'
                : 'The Screen light in the Live lights tab says how, for every profile.'}
              <button class="btn btn-sm" onclick={onlivelights}>Open Live lights</button>
            </p>
          {/if}
          <p>
            {#if profile.lighting.length && !controller.ready}
              Lighting of its own. Connect a keyboard to see what it is.
            {:else if profile.lighting.length}
              {describeSettings(profile.lighting, lighting)}
            {:else if profile.matchScreen}
              <span class="muted">Otherwise the keyboard's own lighting.</span>
            {:else}
              <span class="muted">
                {profile.apps.length
                  ? 'Same as the default profile.'
                  : "The keyboard's own lighting."}
              </span>
            {/if}
          </p>
          <div class="row">
            <button
              class="btn btn-sm"
              disabled={!lightingNow.length || plugins.lights.off}
              onclick={() => store.setLighting(lightingNow)}
            >
              Use current lighting
            </button>
            {#if store.scenes.length}
              <select aria-label="Use a scene" onchange={(event) => takeScene(event.currentTarget)}>
                <option value="">Use a scene…</option>
                {#each store.scenes as scene, index (index)}
                  <option value={index}>{scene.name}</option>
                {/each}
              </select>
            {/if}
            {#if profile.lighting.length}
              <button class="btn btn-ghost btn-sm" onclick={() => store.setLighting([])}>
                Clear lighting
              </button>
            {/if}
          </div>
          <p class="muted small">
            {#if !controller.ready}
              Connect a keyboard to use its current lighting here.
            {:else if plugins.lights.off}
              The lights are off. Turn them back on to use how the keyboard looks.
            {:else}
              Set up the lighting in the Lighting tab, then use it here.
            {/if}
          </p>
        </section>
      {/if}
    </div>

    <SavedLine {store} {toasts} tab="profiles" {onentry} onprofile={show} />
  </div>
{:else}
  <p class="muted">Loading profiles…</p>
{/if}

<style>
  .error-text:empty {
    margin: 0;
  }

  .check {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }

  .pause {
    margin-left: auto;
    font-weight: 600;
  }

  .now {
    margin: 0;
  }

  .stay {
    margin-top: 0.6rem;
  }

  .layout {
    display: grid;
    grid-template-columns: minmax(12rem, 16rem) 1fr;
    gap: 1rem;
    margin-top: 1rem;
    align-items: start;
  }

  .layout .card + .card {
    margin-top: 0;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
  }

  .item {
    display: flex;
    flex-direction: column;
    gap: 0.1rem;
    padding: 0.55rem 0.7rem;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .item:hover {
    background: var(--surface-2);
  }

  .item.active {
    border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    background: var(--accent-soft);
  }

  .name {
    font-weight: 600;
  }

  .small {
    margin: 0.4rem 0 0;
    font-size: 0.82rem;
    overflow-wrap: anywhere;
  }

  .item .small {
    margin: 0;
  }

  .beside {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
    margin: 0;
  }

  .editor h3 {
    margin: 1.3rem 0 0.5rem;
    font-size: 0.95rem;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 0.5rem;
    margin-top: 0.5rem;
  }

  .grow {
    flex: 1 1 12rem;
  }

  .label {
    display: block;
    margin-bottom: 0.3rem;
    color: var(--muted);
    font-size: 0.85rem;
  }

  label.grow input {
    width: 100%;
  }

  .chip.app {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    color: var(--text);
    cursor: default;
  }

  .chip.app button {
    border: none;
    background: none;
    color: var(--muted);
    font: inherit;
    cursor: pointer;
  }

  .chip.app button:hover {
    color: var(--danger);
  }

  @media (max-width: 760px) {
    .layout {
      grid-template-columns: 1fr;
    }
  }
</style>
