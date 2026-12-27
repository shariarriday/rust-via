<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import Icon from '../common/Icon.svelte';
  import { editorOf } from './editors';
  import { TRIAL_MS, type PluginStatus } from '$lib/plugins/model';
  import { unseen } from '$lib/plugins/visible';
  import { Draft } from '$lib/state/draft.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage, sleep } from '$lib/utils/async';

  interface Props {
    plugin: PluginStatus;
    store: PluginsStore;
    toasts: ToastStore;
    /** Whether it is at an end of the list. */
    first: boolean;
    last: boolean;
  }

  let { plugin, store, toasts, first, last }: Props = $props();
  const draft = untrack(
    () => new Draft(plugin.settings, (settings) => store.configure(plugin.id, settings)),
  );
  const Editor = $derived(editorOf(plugin));
  const showing = $derived(store.lights.owner === plugin.id);
  const hidden = $derived(unseen({ ...plugin, settings: draft.settings }, store.lights));
  const canShow = $derived(!hidden && store.lights.strip !== 'idle' && !store.lights.off);
  let trying = $state(false);
  /** Counts changes made next to the editor, which starts anew to show them. */
  let changes = $state(0);

  $effect(() => draft.touch());
  onDestroy(() => void draft.flush());

  async function enable(box: HTMLInputElement) {
    try {
      await store.enable(plugin.id, box.checked);
    } catch (error) {
      box.checked = plugin.enabled;
      toasts.push('error', errorMessage(error));
    }
  }

  function lightKeys() {
    draft.settings = { ...draft.settings, keys: true };
    changes++;
  }

  async function tryOut() {
    trying = true;
    try {
      await draft.flush();
      if (!(await store.show(plugin.id))) {
        toasts.push('info', `${plugin.name} has nothing to show at this moment.`);
      }
      await sleep(TRIAL_MS);
    } catch (error) {
      toasts.push('error', errorMessage(error));
    } finally {
      trying = false;
    }
  }

  const move = (by: -1 | 1) =>
    store.move(plugin.id, by).catch((error) => toasts.push('error', errorMessage(error)));
</script>

<section class="card plugin" aria-label={plugin.name}>
  <div class="head">
    <div>
      <h3>
        {plugin.name}
        {#if showing}<span class="badge">On the light bar</span>{/if}
      </h3>
      <p class="muted">{plugin.description}</p>
      {#if plugin.program}<p class="muted">Runs <code>{plugin.program}</code></p>{/if}
    </div>
    <div class="order">
      <button
        class="btn btn-sm"
        aria-label="Move {plugin.name} up"
        disabled={first}
        onclick={() => move(-1)}
      >
        <Icon name="up" size={16} />
      </button>
      <button
        class="btn btn-sm"
        aria-label="Move {plugin.name} down"
        disabled={last}
        onclick={() => move(1)}
      >
        <Icon name="down" size={16} />
      </button>
    </div>
    <label class="switch">
      <input
        type="checkbox"
        role="switch"
        aria-label={plugin.name}
        checked={plugin.enabled}
        onchange={(event) => enable(event.currentTarget)}
      />
      {plugin.enabled ? 'On' : 'Off'}
    </label>
  </div>
  {#if plugin.enabled}
    {#if hidden}
      <div class="hint">
        <p>
          You see nothing of this plugin: this keyboard has no light bar the app can draw on, and
          {hidden === 'keys' ? 'the plugin leaves the keys alone.' : 'the plugin needs one.'}
        </p>
        {#if hidden === 'keys'}
          <button class="btn btn-sm" onclick={lightKeys}>Light the keys</button>
        {/if}
      </div>
    {:else if canShow}
      <button class="btn btn-sm try-out" disabled={trying} onclick={tryOut}>
        {trying ? 'Showing…' : 'Show for 5 seconds'}
      </button>
    {/if}
    {#key changes}
      <Editor {draft} {plugin} {store} />
    {/key}
    {#if draft.problem}<p class="error-text" role="alert">{draft.problem}</p>{/if}
  {/if}
  {#if plugin.problem}<p class="error-text" role="alert">{plugin.problem}</p>{/if}
</section>

<style>
  .plugin {
    display: grid;
    gap: 0.85rem;
    grid-template-columns: minmax(0, 1fr);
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

  .try-out {
    justify-self: start;
  }

  .switch {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 3.6rem;
    font-weight: 600;
    white-space: nowrap;
  }

  .badge {
    margin-left: 0.4rem;
    padding: 0.05rem 0.5rem;
    border-radius: 999px;
    background: var(--success-soft);
    color: var(--success);
    font-size: 0.75rem;
    font-weight: 700;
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
