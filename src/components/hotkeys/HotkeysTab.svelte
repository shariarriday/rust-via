<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import Icon from '../common/Icon.svelte';
  import Problems from '../profiles/Problems.svelte';
  import SavedLine from '../profiles/SavedLine.svelte';
  import FirstHotkeys from './FirstHotkeys.svelte';
  import HotkeyList from './HotkeyList.svelte';
  import HotkeySettings from './HotkeySettings.svelte';
  import KeyFinder from './KeyFinder.svelte';
  import MacroLibrary from './MacroLibrary.svelte';
  import OnThisTab, { CARDS } from './OnThisTab.svelte';
  import RulesCard from './RulesCard.svelte';
  import SnippetList from './SnippetList.svelte';
  import TryHotkeys from './TryHotkeys.svelte';
  import WorthALook from './WorthALook.svelte';
  import { describeBinding } from '$lib/profiles/actions';
  import { tellAlone } from '$lib/profiles/check';
  import { aloneIn, isOn, sameKeys, type Hotkey } from '$lib/profiles/hotkeys';
  import type { Binding, Macro, Profile, Rule, Snippet } from '$lib/profiles/model';
  import type { Starter } from '$lib/profiles/starters';
  import type { AppStore } from '$lib/state/app.svelte';
  import { Folds } from '$lib/state/folds.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { Entry } from '$lib/state/matters.svelte';
  import { occasions } from '$lib/state/occasions';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    store: ProfilesStore;
    plugins: PluginsStore;
    toasts: ToastStore;
    app?: AppStore | null;
    /** Tells which keys the connected keyboard has. */
    controller?: KeyboardController | null;
    /** Shows the hotkeys of this profile only. */
    only?: Profile | null;
    /** What to go to at first. */
    entry?: Entry | null;
    /** Shows a profile in the Profiles tab. */
    onprofile: (profile: Profile) => void;
  }

  let {
    store,
    plugins,
    toasts,
    app = null,
    controller = null,
    only = $bindable(null),
    entry = null,
    onprofile,
  }: Props = $props();
  let filter = $state('');
  /** Keys that were pressed to find their hotkeys. */
  let keys = $state('');
  let heading = $state<HTMLElement>();
  let trying = $state<TryHotkeys>();
  let target = $state(untrack(() => Math.max(only ? store.profiles.indexOf(only) : 0, 0)));
  const hotkeys = $derived(store.hotkeys);
  /** It may be gone, as after undoing something. */
  const shownOnly = $derived(only && store.profiles.includes(only) ? only : null);
  const references = $derived(store.references(plugins.plugins));
  const alone = $derived(aloneIn(store.working));
  /** Whoever had nothing when the tab opened may want more than one of the offers. */
  let begins = $state(false);
  $effect.pre(() => {
    if (store.loaded) begins = untrack(() => store.isNew);
  });

  onMount(() => {
    void store.loadComputer();
    if (entry) void show(entry);
  });

  /** So few that somebody who looked for them wants to see all of each. */
  const FEW = 3;
  const isSearching = $derived(Boolean(filter.trim() || keys || shownOnly));
  /** Those the user is at work on since the search began. They stay, whatever they say by now. */
  const kept = new SvelteSet<Binding>();
  $effect(() => {
    void [filter, keys, shownOnly];
    untrack(() => kept.clear());
  });

  function isShown({ profile, binding }: Hotkey): boolean {
    if (shownOnly && shownOnly !== profile) return false;
    if (kept.has(binding)) return true;
    if (keys) return isOn(binding.trigger, keys);
    const { trigger, action, value } = binding;
    const words = [profile.name, trigger, action, value, describeBinding(binding, references)];
    return words.join(' ').toLowerCase().includes(filter.trim().toLowerCase());
  }
  const visible = $derived(hotkeys.filter(isShown));

  const folds = {
    hotkeys: new Folds<Binding>(
      () => visible.map(({ binding }) => binding),
      () => isSearching && visible.length <= FEW,
    ),
    rules: new Folds<Rule>(() => store.rules),
    macros: new Folds<Macro>(() => store.macros),
    snippets: new Folds<Snippet>(() => store.snippets),
  };

  function showAll() {
    only = null;
    // The button goes away, and the whole list begins here.
    heading?.focus();
  }

  /** Has a hotkey in the list, whatever was looked for. */
  async function uncover(binding: Binding) {
    if (visible.some((one) => one.binding === binding)) return;
    filter = keys = '';
    only = null;
    await tick();
  }

  async function addTo(profile: Profile | undefined) {
    const binding = store.addBinding(profile);
    // Whoever adds one wants to see it.
    if (shownOnly !== profile) only = null;
    await tick();
    kept.add(binding);
    await folds.hotkeys.enter(binding);
  }

  /** Unfolds an entry of any list, and goes to what it lacks. */
  async function show(entry: Entry) {
    if (store.rules.includes(entry as Rule)) await folds.rules.enter(entry as Rule);
    else if (store.macros.includes(entry as Macro)) await folds.macros.enter(entry as Macro);
    else if (store.snippets.includes(entry as Snippet))
      await folds.snippets.enter(entry as Snippet);
    else {
      await uncover(entry as Binding);
      await folds.hotkeys.enter(entry as Binding);
    }
  }

  async function begin(starter: Starter) {
    const [first] = store.addStarter(starter);
    if (!first) return;
    const isWhole = starter.bindings?.every(({ trigger }) => trigger) ?? false;
    if (isWhole) await folds.hotkeys.goTo(first as Binding);
    else await show(first);
  }

  /** Tells what begins to work, by its keys, as that is the moment to try it. */
  const known = new SvelteSet<string>();
  let began = false;
  /** The message about the last one. */
  let offer = 0;
  onDestroy(() => toasts.dismiss(offer));
  $effect(() => {
    const { atWork } = store;
    if (!atWork) return;
    untrack(() => {
      const all = atWork.map((one) =>
        'typed' in one
          ? { one, keys: one.typed, id: one.typed }
          : { one, keys: one.trigger.trim(), id: `${sameKeys(one.trigger)} ${one.when}` },
      );
      const last = all.findLast(({ id }) => !known.has(id));
      all.forEach(({ id }) => known.add(id));
      if (began && last) offerToTry(last.keys, last.one);
      began = true;
    });
  });

  function offerToTry(keys: string, one: Binding | Snippet) {
    const profile = store.profiles.find(({ bindings }) => bindings.includes(one as Binding));
    const run = () => trying?.enter(profile?.name ?? '');
    toasts.dismiss(offer);
    offer = toasts.offer('success', `${keys} works now.`, { label: 'Try it', run });
  }
</script>

{#if store.loaded}
  <div {@attach occasions(store)}>
    {#if !begins}<OnThisTab {store} />{/if}
    <section class="card" aria-label="Hotkeys">
      <div class="card-head">
        <h2 id={CARDS.hotkeys} tabindex="-1" bind:this={heading}>
          <Icon name="hotkeys" /> Hotkeys
        </h2>
        {#if hotkeys.length}
          <KeyFinder
            bind:words={filter}
            bind:keys
            {hotkeys}
            profiles={store.profiles}
            onfound={() => visible[0] && void folds.hotkeys.enter(visible[0].binding)}
          />
        {/if}
        <p>
          They work in the background, and rest while this window is in front. On Windows they work
          on any keyboard, on Linux on the VIA keyboard while it is on its cable.
          {#if alone.length}Those for every app also rest in {tellAlone(alone)}.{/if}
        </p>
      </div>
      <Problems {store} />
      {#if begins}
        <FirstHotkeys {store} legends={app?.legends.layout ?? null} onadd={begin} />
      {/if}
      <WorthALook
        {hotkeys}
        {references}
        {controller}
        matter={store.matters.of}
        onshow={({ binding }) => void show(binding)}
      />
      {#if shownOnly}
        <p>
          These are the hotkeys of <strong>{shownOnly.name || 'Unnamed'}</strong>.
          <button class="btn btn-sm" onclick={showAll}>Show those of every profile</button>
        </p>
      {/if}

      <div class="add">
        <button
          class="btn btn-sm"
          {@attach folds.hotkeys.endAt}
          onclick={() => void addTo(store.profiles[target] ?? store.profiles[0])}
        >
          Add hotkey
        </button>
        {#if store.profiles.length > 1}
          <label>
            for
            <select aria-label="Profile of the new hotkey" bind:value={target}>
              {#each store.profiles as profile, index (index)}
                <option value={index}>
                  {profile.name || 'Unnamed'}{profile.apps.length ? '' : ' (every app)'}
                </option>
              {/each}
            </select>
          </label>
        {/if}
      </div>

      {#if visible.length}
        <HotkeyList
          {store}
          {toasts}
          hotkeys={visible}
          folds={folds.hotkeys}
          {references}
          onedit={(binding) => kept.add(binding)}
        />
      {:else if (shownOnly?.bindings ?? hotkeys).length}
        <p class="muted">Nothing matches.</p>
      {:else}
        <p class="muted">No hotkeys yet.</p>
      {/if}

      <HotkeySettings {store} {app} />
    </section>

    <TryHotkeys {store} bind:this={trying} />

    <RulesCard {store} {references} {toasts} folds={folds.rules} />

    <section class="card" aria-label="Computer macros" data-starts-itself>
      <div class="card-head">
        <h2 id={CARDS.macros} tabindex="-1"><Icon name="macros" /> Computer macros</h2>
        <p>
          The app plays these on this computer, while it runs: as long and as many as you like.
          Besides typing they can do what hotkeys do, step by step. Keyboard macros, on a tab of
          their own, are in the keyboard and also work on other computers.
        </p>
      </div>
      <MacroLibrary {store} {references} {toasts} folds={folds.macros} />
    </section>

    <section class="card" aria-label="Text shortcuts" data-starts-itself>
      <div class="card-head">
        <h2 id={CARDS.snippets} tabindex="-1"><Icon name="macros" /> Text shortcuts</h2>
        <p>
          Type a few characters in any app, and something longer takes their place. To notice them,
          the last 32 characters are remembered while there are shortcuts, in memory only.
          {#if alone.length}They rest in {tellAlone(alone)}.{/if}
        </p>
      </div>
      <SnippetList {store} {toasts} folds={folds.snippets} />
    </section>

    <SavedLine {store} {toasts} tab="hotkeys" onentry={show} {onprofile} />
  </div>
{:else}
  <p class="muted">Loading hotkeys…</p>
{/if}

<style>
  .add {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin: 0.4rem 0;
  }
</style>
