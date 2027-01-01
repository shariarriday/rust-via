<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import Icon from '../common/Icon.svelte';
  import { editorOf, type Surroundings } from './editors';
  import { SCREEN_LIGHT, TRIAL_MS, type PluginStatus } from '$lib/plugins/model';
  import { doing, unseen } from '$lib/plugins/visible';
  import { Draft } from '$lib/state/draft.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage, sleep } from '$lib/utils/async';

  interface Props extends Surroundings {
    plugin: PluginStatus;
    store: PluginsStore;
    toasts: ToastStore;
  }

  let { plugin, store, toasts, profiles = null, musicKeys }: Props = $props();
  const draft = untrack(
    () => new Draft(plugin.settings, (settings) => store.configure(plugin.id, settings)),
  );
  const Editor = $derived(editorOf(plugin));
  /** Profiles use the settings of the screen light while it is off, too. */
  const open = $derived(
    plugin.enabled || (plugin.id === SCREEN_LIGHT && !!profiles?.matching.length),
  );
  const paused = $derived(profiles?.status?.paused ?? false);
  const now = $derived(doing(plugin, store.plugins, store.lights, paused));
  const hidden = $derived(unseen({ ...plugin, settings: draft.settings }, store.lights));
  const canShow = $derived(
    !hidden && !paused && store.lights.strip !== 'idle' && !store.lights.off,
  );
  const body = $derived(`light-${plugin.id}`);
  let trying = $state(false);
  /** It was made to light the keys, when the user turned it on for the first time. */
  let lit = $state(false);
  /** Counts changes made outside the editor, which starts anew to show them. */
  let changes = $state(0);

  $effect(() => {
    const { settings } = plugin;
    untrack(() => {
      if (draft.follow(settings)) changes++;
    });
  });
  $effect(() => draft.touch());
  onDestroy(() => void draft.flush());

  async function enable(box: HTMLInputElement) {
    lit = false;
    try {
      // An edit that is still waiting would undo what turning it on changes.
      await draft.flush();
      const how = await store.enable(plugin.id, box.checked);
      lit = how.lightsKeys;
      await tick();
      if (how.first && canShow) await tryOut(true);
    } catch (error) {
      box.checked = plugin.enabled;
      toasts.push('error', errorMessage(error));
    }
  }

  function lightKeys() {
    draft.settings = { ...draft.settings, keys: true };
    changes++;
  }

  async function tryOut(begun = false) {
    trying = true;
    try {
      await draft.flush();
      if (await store.show(plugin.id, begun)) {
        await sleep(TRIAL_MS);
      } else {
        const soon = begun ? ' It shows by itself as soon as it has.' : '';
        toasts.push('info', `${plugin.name} has nothing to show at this moment.${soon}`);
      }
    } catch (error) {
      toasts.push('error', errorMessage(error));
    } finally {
      trying = false;
    }
  }

  const move = (by: -1 | 1) =>
    store.move(plugin.id, by).catch((error) => toasts.push('error', errorMessage(error)));
</script>

<section class="card plugin" class:closed={!open} aria-label={plugin.name}>
  <div class="head">
    <div>
      <h3>
        {plugin.name}
        {#if now}<span class="now" class:shows={now.shows}>{now.text}</span>{/if}
      </h3>
      <p class="muted">{plugin.description}</p>
      {#if open && plugin.program}<p class="muted">Runs <code>{plugin.program}</code></p>{/if}
      <!-- Always there, as screen readers only read out what changes in it. -->
      <div aria-live="polite">
        {#if lit && plugin.enabled && !hidden}
          <p>
            The app cannot draw on a light bar on this keyboard, so this lights the keys instead.
            You can change that below.
          </p>
        {/if}
      </div>
    </div>
    {#if plugin.enabled}
      <div class="order">
        <button
          class="btn btn-sm"
          aria-label="Move {plugin.name} up"
          disabled={!store.beside(plugin.id, -1)}
          onclick={() => move(-1)}
        >
          <Icon name="up" size={16} />
        </button>
        <button
          class="btn btn-sm"
          aria-label="Move {plugin.name} down"
          disabled={!store.beside(plugin.id, 1)}
          onclick={() => move(1)}
        >
          <Icon name="down" size={16} />
        </button>
      </div>
    {/if}
    <label class="switch">
      <input
        type="checkbox"
        role="switch"
        aria-label={plugin.name}
        aria-expanded={open}
        aria-controls={open ? body : undefined}
        checked={plugin.enabled}
        onchange={(event) => enable(event.currentTarget)}
      />
      {plugin.enabled ? 'On' : 'Off'}
    </label>
  </div>

  {#if open}
    <div class="body" id={body} role="group" aria-label="{plugin.name}: settings">
      {#if hidden}
        <div class="hint">
          <p>
            You see nothing of this: the keyboard has no light bar the app can draw on, and
            {hidden === 'keys' ? 'the keys are left alone.' : 'this needs one.'}
          </p>
          {#if hidden === 'keys'}
            <button class="btn btn-sm" onclick={lightKeys}>Light the keys</button>
          {/if}
        </div>
      {:else if plugin.enabled && canShow}
        <button class="btn btn-sm try-out" disabled={trying} onclick={() => tryOut()}>
          {trying ? 'Showing…' : 'Show for 5 seconds'}
        </button>
      {/if}
      {#key changes}
        <Editor {draft} {plugin} {store} {profiles} {musicKeys} />
      {/key}
      {#if draft.problem}<p class="error-text" role="alert">{draft.problem}</p>{/if}
    </div>
  {/if}
  {#if plugin.problem}<p class="error-text" role="alert">{plugin.problem}</p>{/if}
</section>

<style>
  .plugin,
  .body {
    display: grid;
    gap: 0.85rem;
    grid-template-columns: minmax(0, 1fr);
  }

  .try-out {
    justify-self: start;
  }

  .head {
    display: flex;
    align-items: start;
    gap: 1rem;
  }

  .head > div:first-child {
    flex: 1;
    min-width: 0;
  }

  .order {
    display: flex;
    gap: 0.25rem;
  }

  .order button {
    padding: 0.25rem 0.4rem;
    line-height: 0;
  }

  h3,
  p {
    margin: 0;
  }

  p {
    font-size: 0.88rem;
  }

  .hint {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem 1rem;
  }

  .closed {
    padding-block: 0.6rem;
  }

  .closed .head {
    align-items: center;
  }

  .closed .head > div:first-child {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 0.8rem;
  }

  /* One line for one that is off, where there is room for it. */
  .closed p.muted {
    flex: 1 1 18rem;
    min-width: 0;
  }

  .switch {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 3.6rem;
    font-weight: 600;
    white-space: nowrap;
  }

  .now {
    margin-left: 0.4rem;
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 700;
  }

  .now.shows {
    padding: 0.05rem 0.5rem;
    border-radius: 999px;
    background: var(--success-soft);
    color: var(--success);
  }

  .plugin :global(.fields) {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
    gap: 0.8rem 1.2rem;
    align-items: end;
  }

  .plugin :global(.fields select) {
    width: 100%;
  }

  .plugin :global(.label) {
    display: block;
    margin-bottom: 0.3rem;
    color: var(--muted);
    font-size: 0.85rem;
  }

  .plugin :global(.check) {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }

  .plugin :global(input[type='color']) {
    width: 2rem;
    height: 1.8rem;
    padding: 0;
    border: none;
    background: none;
    cursor: pointer;
  }

  code {
    overflow-wrap: anywhere;
  }
</style>
