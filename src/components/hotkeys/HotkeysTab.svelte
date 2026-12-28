<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from '../common/Icon.svelte';
  import Toggle from '../common/Toggle.svelte';
  import RangeField from '../common/RangeField.svelte';
  import BindingEditor from '../profiles/BindingEditor.svelte';
  import Problems from '../profiles/Problems.svelte';
  import SaveBar from '../profiles/SaveBar.svelte';
  import KeyFinder from './KeyFinder.svelte';
  import MacroLibrary from './MacroLibrary.svelte';
  import RulesCard from './RulesCard.svelte';
  import SnippetList from './SnippetList.svelte';
  import WorthALook from './WorthALook.svelte';
  import { tellAlone } from '$lib/profiles/check';
  import { aloneIn, isOn, listHotkeys, type Hotkey } from '$lib/profiles/hotkeys';
  import type { AppStore } from '$lib/state/app.svelte';
  import type { ConfirmStore } from '$lib/state/confirm.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    store: ProfilesStore;
    plugins: PluginsStore;
    toasts: ToastStore;
    confirm: ConfirmStore;
    app?: AppStore | null;
    /** Tells which keys the connected keyboard has. */
    controller?: KeyboardController | null;
  }

  let { store, plugins, toasts, confirm, app = null, controller = null }: Props = $props();
  let filter = $state('');
  /** Keys that were pressed to find their hotkeys. */
  let keys = $state('');
  let card = $state<HTMLElement>();
  let target = $state(0);
  const hotkeys = $derived(listHotkeys(store.profiles));
  const references = $derived(store.references(plugins.plugins));
  const alone = $derived(aloneIn(store.profiles));

  onMount(() => void store.loadComputer());

  /** A new one, without keys yet, always shows. */
  function shown({ profile, binding }: Hotkey): boolean {
    if (keys && binding.trigger) return isOn(binding.trigger, keys);
    const words = `${profile.name} ${binding.trigger} ${binding.action} ${binding.value}`;
    return !binding.trigger || words.toLowerCase().includes(filter.trim().toLowerCase());
  }
  const visible = $derived(hotkeys.filter(shown));

  async function goTo(hotkey: Hotkey) {
    filter = keys = '';
    await tick();
    const row = card?.querySelectorAll('.hotkey')[hotkeys.indexOf(hotkey)];
    row?.querySelector<HTMLElement>('input[type="text"]')?.focus();
  }
</script>

{#if store.loaded}
  <section class="card" aria-label="Hotkeys" bind:this={card}>
    <div class="card-head">
      <h2><Icon name="hotkeys" /> Hotkeys</h2>
      <KeyFinder bind:words={filter} bind:keys {hotkeys} profiles={store.profiles} />
      <p>
        Every hotkey of every profile. They work in the background, and rest while this window is in
        front. On Windows they work on any keyboard, on Linux on the VIA keyboard while it is on its
        cable.
        {#if alone.length}Those for every app also rest in {tellAlone(alone)}.{/if}
      </p>
    </div>
    <Problems {store} />
    <WorthALook {hotkeys} {references} {controller} onshow={goTo} />

    {#each visible as { profile, binding, index, note } (binding)}
      <div class="hotkey">
        <span class="chip" title="Profile">{profile.name || 'Unnamed'}</span>
        <div class="editor">
          <BindingEditor
            bind:binding={profile.bindings[index]!}
            name={binding.trigger || 'without keys'}
            {references}
            onremove={() => profile.bindings.splice(index, 1)}
          />
          {#if note}<p class={note.clash ? 'error-text' : 'muted'}>{note.text}</p>{/if}
        </div>
      </div>
    {:else}
      <p class="muted">{hotkeys.length ? 'Nothing matches.' : 'No hotkeys yet.'}</p>
    {/each}

    <div class="add">
      <select aria-label="Profile of the new hotkey" bind:value={target}>
        {#each store.profiles as profile, index (index)}
          <option value={index}>
            {profile.name || 'Unnamed'}{profile.apps.length ? '' : ' (every app)'}
          </option>
        {/each}
      </select>
      <button
        class="btn btn-sm"
        disabled={!store.profiles.length}
        onclick={() => store.addBinding(store.profiles[target] ?? store.profiles[0])}
      >
        Add hotkey
      </button>
      <div class="tap">
        <RangeField
          label="Held after"
          min={100}
          max={500}
          step={10}
          unit=" ms"
          bind:value={store.tapTime}
        />
      </div>
    </div>
    <p class="muted small">
      One key can do up to three things: tapped, held and double-tapped, such as Caps Lock that is
      Esc when tapped and Ctrl when held. Such a key waits a moment to see which one it is.
    </p>
    <p class="muted small">
      Any key can also be held for another one, such as CAPS+T or SPACE+J. To record that, hold the
      first key while you press the second. By itself such a key types once you let go of it.
    </p>
    {#if app?.labels}
      <div class="labels">
        <Toggle
          label="Say on the screen what a hotkey did"
          on={app.labels.on}
          onturn={app.turnLabels}
        />
        <p class="muted small">
          For a moment, where nothing else shows it: “Sound: Headset”, “Volume 40%”, or why it did
          not work.
          {#if app.labels.takesFocus}
            Your desktop may take the keys away from the app you are using meanwhile, so this is off
            unless you want it.
          {/if}
        </p>
      </div>
    {/if}
  </section>

  <RulesCard {store} {references} />

  <section class="card" aria-label="Macro library">
    <div class="card-head">
      <h2><Icon name="macros" /> Macro library</h2>
      <p>
        Macros this computer plays, as long and as many as you like. Besides typing they can do what
        hotkeys do, step by step. The ones on the Macros tab live on the keyboard and also work on
        other computers.
      </p>
    </div>
    <MacroLibrary {store} {references} {confirm} />
  </section>

  <section class="card" aria-label="Text shortcuts">
    <div class="card-head">
      <h2><Icon name="macros" /> Text shortcuts</h2>
      <p>
        Type a few characters in any app, and something longer takes their place. To notice them,
        the last 32 characters are remembered while there are shortcuts, in memory only.
        {#if alone.length}They rest in {tellAlone(alone)}.{/if}
      </p>
    </div>
    <SnippetList {store} />
  </section>

  <SaveBar {store} {toasts} />
{:else}
  <p class="muted">Loading hotkeys…</p>
{/if}

<style>
  .hotkey {
    display: flex;
    align-items: start;
    gap: 0.6rem;
  }

  .hotkey .chip {
    margin-top: 0.65rem;
    max-width: 9rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: default;
  }

  .editor {
    flex: 1;
    min-width: 0;
  }

  .editor p {
    margin: 0.25rem 0 0 1.6rem;
    font-size: 0.85rem;
  }

  .tap {
    margin-left: auto;
  }

  .small {
    margin: 0.8rem 0 0;
    font-size: 0.85rem;
  }

  .labels {
    margin-top: 1rem;
  }

  .labels .small {
    margin: 0.2rem 0 0;
  }

  .add {
    display: flex;
    align-items: end;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin-top: 1rem;
  }

  @media (max-width: 760px) {
    .hotkey {
      flex-direction: column;
      gap: 0;
    }
  }
</style>
