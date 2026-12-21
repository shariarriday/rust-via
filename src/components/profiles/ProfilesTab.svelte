<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../common/Icon.svelte';
  import { collectControls } from '$lib/definition/menus';
  import { findLightingControls } from '$lib/lighting/preview';
  import {
    ACTIONS,
    appId,
    currentLighting,
    describeSettings,
    displayLabel,
    screenCommands,
    triggerFromEvent,
    type Binding,
  } from '$lib/profiles/model';
  import type { ConfirmStore } from '$lib/state/confirm.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';

  interface Props {
    controller: KeyboardController;
    store: ProfilesStore;
    toasts: ToastStore;
    confirm: ConfirmStore;
  }

  let { controller, store, toasts, confirm }: Props = $props();
  const lighting = $derived(
    findLightingControls(collectControls(controller.definition?.menus ?? [])),
  );
  const lightingNow = $derived(currentLighting(lighting, controller.menuValues));
  /** The keyboard's settings that show one colour; null when it cannot follow the screen. */
  const colourCommands = $derived(screenCommands(lighting));
  /** Recently used apps that have no profile yet. */
  const suggestions = $derived(
    (store.status?.recentApps ?? [])
      .filter((app) => !store.profiles.some((p) => p.apps.some((a) => appId(a) === appId(app))))
      .slice(0, 6),
  );

  const forApp = $derived(store.status?.app ? ` for ${store.status.app}` : '');
  const following = $derived(store.status?.screen ? ', following the screen' : '');
  /** The profile used for every app without one of its own. */
  const defaultIndex = $derived(store.profiles.findIndex((p) => p.apps.length === 0));

  let newApp = $state('');

  onMount(() => void store.loadDisplays());
  /** The binding whose trigger is being recorded. */
  let recording = $state<number | null>(null);

  function startRecording(index: number) {
    recording = index;
    document.getElementById(`trigger-${index}`)?.focus();
  }

  function record(event: KeyboardEvent, binding: Binding, index: number) {
    if (recording !== index) return;
    // Esc cancels and Tab moves on, as everywhere else; type "ESC" or "TAB" to use them.
    if (event.key === 'Escape' || event.key === 'Tab') {
      recording = null;
      return;
    }
    event.preventDefault();
    const trigger = triggerFromEvent(event);
    if (!trigger) return;
    binding.trigger = trigger;
    recording = null;
  }

  async function save() {
    try {
      await store.save();
      toasts.push('success', 'Profiles saved.');
    } catch (error) {
      toasts.push('error', `Could not save profiles: ${errorMessage(error)}`);
    }
  }

  async function setPaused(box: HTMLInputElement) {
    try {
      await store.setPaused(box.checked);
    } catch (error) {
      box.checked = store.status?.paused ?? false;
      toasts.push('error', errorMessage(error));
    }
  }

  async function removeProfile(name: string) {
    const ok = await confirm.ask({
      title: `Delete "${name}"?`,
      message: 'Its keys and lighting are removed when you save.',
      confirmLabel: 'Delete profile',
      danger: true,
    });
    if (ok) store.removeProfile(store.selected);
  }

  function addApp(event: SubmitEvent) {
    event.preventDefault();
    store.addApp(newApp);
    newApp = '';
  }
</script>

{#if store.loaded}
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
        Change what keys do and how the keyboard lights up, depending on the app in front. Profiles
        keep working in the background while this window is closed.
      </p>
    </div>
    <p class="now" role="status">
      {#if store.status?.paused}
        Paused: keys and lighting are left as they are.
      {:else if store.status?.resting}
        Resting while this window is in front, so keys can be recorded and lighting edited.
      {:else}
        Using <strong>{store.status?.profile ?? 'no profile'}</strong>{forApp}{following}.
      {/if}
    </p>
    {#each store.status?.problems ?? [] as problem (problem)}
      <p class="error-text">{problem}</p>
    {/each}
  </section>

  <div class="layout">
    <nav class="card list" aria-label="Profiles">
      {#each store.profiles as profile, index (index)}
        <button
          class="item"
          class:active={index === store.selected}
          aria-current={index === store.selected}
          onclick={() => (store.selected = index)}
        >
          <span class="name">{profile.name || 'Unnamed'}</span>
          <span class="muted small">
            {profile.apps.length ? profile.apps.join(', ') : 'Every app'}
          </span>
        </button>
      {/each}
      <button class="btn btn-sm" onclick={() => store.addProfile()}>New profile</button>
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
            <input type="text" bind:value={profile.name} />
          </label>
          <button class="btn btn-ghost btn-sm" onclick={() => removeProfile(profile.name)}>
            Delete profile
          </button>
        </div>

        <h3>Apps</h3>
        {#if profile.apps.length}
          <div class="chip-tabs">
            {#each profile.apps as app, index (app)}
              <span class="chip app">
                {app}
                <button aria-label="Remove {app}" onclick={() => profile.apps.splice(index, 1)}>
                  ×
                </button>
              </span>
            {/each}
          </div>
        {:else if store.selected === defaultIndex}
          <p class="muted">No apps: the default profile, used for every other app.</p>
        {:else}
          <p class="error-text">
            Add the apps this profile is for: only one profile can have none.
          </p>
        {/if}
        <form class="row" onsubmit={addApp}>
          <input
            type="text"
            class="grow"
            list="recent-apps"
            placeholder="Program, e.g. code.exe"
            aria-label="App to add"
            bind:value={newApp}
          />
          <button class="btn btn-sm" type="submit" disabled={!newApp.trim()}>Add app</button>
        </form>
        <datalist id="recent-apps">
          {#each store.status?.recentApps ?? [] as app (app)}<option value={app}></option>{/each}
        </datalist>

        <h3>Keys</h3>
        {#each profile.bindings as binding, index (index)}
          <div class="binding">
            <input
              id="trigger-{index}"
              type="text"
              class:recording={recording === index}
              aria-label="Key or shortcut"
              placeholder={recording === index ? 'Press keys…' : 'e.g. Ctrl+Shift+F1'}
              bind:value={binding.trigger}
              onkeydown={(event) => record(event, binding, index)}
              onblur={() => (recording = null)}
            />
            <button
              class="btn btn-sm"
              aria-label="Record key {index + 1}"
              onclick={() => startRecording(index)}
            >
              Record
            </button>
            <select aria-label="Action" bind:value={binding.action}>
              {#each ACTIONS as action (action.value)}
                <option value={action.value}>{action.label}</option>
              {/each}
            </select>
            <input
              type="text"
              class="grow"
              aria-label="Action value"
              placeholder={ACTIONS.find((a) => a.value === binding.action)?.placeholder}
              bind:value={binding.value}
            />
            <button
              class="btn btn-ghost btn-sm"
              aria-label="Remove key {binding.trigger}"
              onclick={() => profile.bindings.splice(index, 1)}
            >
              Remove
            </button>
          </div>
        {:else}
          <p class="muted">No keys changed.</p>
        {/each}
        <button class="btn btn-sm" onclick={() => store.addBinding()}>Add key</button>

        <h3>Lighting</h3>
        <label class="check">
          <input
            type="checkbox"
            checked={profile.matchScreen}
            disabled={!colourCommands && !profile.matchScreen}
            onchange={(event) => store.setMatchScreen(event.currentTarget.checked, colourCommands)}
          />
          Match the screen's colour
        </label>
        {#if !colourCommands}
          <p class="muted small">
            This keyboard's lighting has no colour to follow the screen with.
          </p>
        {/if}
        <p>
          {#if profile.lighting.length}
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
            disabled={!lightingNow.length}
            onclick={() => store.setLighting(lightingNow)}
          >
            Use current lighting
          </button>
          {#if profile.lighting.length}
            <button class="btn btn-ghost btn-sm" onclick={() => store.setLighting([])}>
              Clear lighting
            </button>
          {/if}
        </div>
        <p class="muted small">Set up the lighting in the Lighting tab, then use it here.</p>
      </section>
    {/if}
  </div>

  <section class="card" aria-label="Screen colour">
    <h3><Icon name="lighting" /> Screen colour</h3>
    <p class="muted">
      How profiles that match the screen colour the keyboard. Profiles rest while this window is in
      front, so switch to another window to see it.
    </p>
    <div class="screen">
      <label>
        <span class="label">Display</span>
        <select bind:value={store.screen.display}>
          {#each store.displays as display, index (index)}
            <option value={index}>{displayLabel(display, index)}</option>
          {/each}
          {#if store.screen.display >= store.displays.length}
            <option value={store.screen.display}>
              Display {store.screen.display + 1} (not connected)
            </option>
          {/if}
        </select>
      </label>
      <label>
        <span class="label">Colour</span>
        <select bind:value={store.screen.mode}>
          <option value="vivid">Vivid: colourful areas count most</option>
          <option value="average">Average of the whole screen</option>
        </select>
      </label>
      <label>
        <span class="label">Updates per second: {store.screen.rate}</span>
        <input type="range" min="1" max="30" bind:value={store.screen.rate} />
      </label>
      <label>
        <span class="label">Smoothing: {store.screen.smoothing}%</span>
        <input type="range" min="0" max="95" step="5" bind:value={store.screen.smoothing} />
      </label>
      <label>
        <span class="label">Saturation: {store.screen.saturation}%</span>
        <input type="range" min="0" max="300" step="10" bind:value={store.screen.saturation} />
      </label>
      <label class="check">
        <input type="checkbox" bind:checked={store.screen.followBrightness} />
        Follow the screen's brightness too
      </label>
    </div>
    {#if store.displaysProblem}<p class="error-text">{store.displaysProblem}</p>{/if}
  </section>

  <div class="actions">
    {#if store.dirty}<span class="muted">Unsaved changes</span>{/if}
    <button class="btn" disabled={!store.dirty} onclick={() => store.revert()}>Revert</button>
    <button class="btn btn-primary" disabled={!store.dirty} onclick={save}>Save profiles</button>
  </div>
{:else}
  <p class="muted">Loading profiles…</p>
{/if}

<style>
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

  .editor h3 {
    margin: 1.3rem 0 0.5rem;
    font-size: 0.95rem;
  }

  .row,
  .binding {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: 0.5rem;
    margin-top: 0.5rem;
  }

  .binding {
    align-items: center;
  }

  .binding input:first-child {
    width: 11rem;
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

  .recording {
    border-color: var(--accent);
    box-shadow: var(--focus-ring);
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

  .screen {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
    gap: 0.8rem 1.2rem;
    align-items: end;
  }

  .screen select,
  .screen input[type='range'] {
    width: 100%;
  }

  .actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 0.6rem;
    margin-top: 1rem;
  }

  @media (max-width: 760px) {
    .layout {
      grid-template-columns: 1fr;
    }
  }
</style>
