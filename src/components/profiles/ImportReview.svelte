<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import AppField from './AppField.svelte';
  import { WHENS, type References } from '$lib/profiles/actions';
  import { chooseApps, outranked, ownersOf, type Adopted } from '$lib/profiles/adopt';
  import { canRun, doingsOf, listens, type Doing } from '$lib/profiles/doings';
  import type { Binding, Profile } from '$lib/profiles/model';
  import type { SharedProfile } from '$lib/profiles/share';
  import { visible } from '$lib/utils/visible';

  // Shows what somebody's profile does, and asks whether to add it. Whatever the file
  // says is shown in full, and through `visible`.
  interface Props {
    offer: Adopted;
    /** Why it could not be added. */
    problem: string;
    references: References;
    /** Those there are, whose apps are not free. */
    profiles: readonly Profile[];
    recentApps: readonly string[];
    onadd: (chosen: SharedProfile) => void;
    oncancel: () => void;
  }

  let { offer, problem, references, profiles, recentApps, onadd, oncancel }: Props = $props();
  const { profile, macros, scenes, leftOut } = untrack(() => offer);

  /** Names in the file go first, as they are what its hotkeys mean. */
  const to = $derived({
    ...references,
    macros,
    profiles: [profile, ...references.profiles],
    scenes: [...scenes, ...references.scenes],
  });
  const kindOf = (binding: Binding, doings: readonly Doing[]) => {
    if (canRun(binding, to)) return 'runs';
    if (listens(binding, to)) return 'listens';
    return doings.some(({ verb }) => verb) ? 'acts' : '';
  };
  const hotkeys = $derived(
    profile.bindings.map((binding, index) => {
      const doings = doingsOf(binding, to);
      const how = WHENS.find(({ value }) => value === binding.when)!.label;
      return { trigger: binding.trigger, index, how, doings, kind: kindOf(binding, doings) };
    }),
  );
  const GROUPS = [
    {
      kind: 'runs',
      title: 'Can run commands',
      hint: "These run a command, open a file or something that is not in this computer's list of apps, or press shortcuts and type, which can do anything on this computer. They are off unless you tick them.",
    },
    {
      kind: 'listens',
      title: 'Turns the microphone on',
      hint: 'Whoever you are in a call with can hear you then. They are off unless you tick them.',
    },
    {
      kind: 'acts',
      title: 'Opens or types something',
      hint: 'Text goes to whatever app is in front, also to a terminal.',
    },
    { kind: '', title: 'Other hotkeys', hint: '' },
  ];
  const listed = (names: readonly string[], between = ', ') =>
    names.map((name) => `“${visible(name)}”`).join(between);
  const namesOf = (all: readonly { readonly name: string }[]) => all.map(({ name }) => name);
  const extras = [
    macros.length && `Macros for your library: ${listed(namesOf(macros))}.`,
    scenes.length && `Lighting scenes: ${listed(namesOf(scenes))}.`,
    profile.lighting.length && 'Lighting of its own for the keyboard.',
    profile.matchScreen && "The keyboard's colour follows the screen.",
    profile.hotkeyLight && 'Lights the keys that have hotkeys.',
  ].filter(Boolean);

  const on = $state(
    untrack(() =>
      hotkeys.map(
        ({ kind, index }) =>
          profile.bindings[index]!.enabled && kind !== 'runs' && kind !== 'listens',
      ),
    ),
  );
  /** Apps to take from the profiles they belong to. */
  let taken = $state<string[]>([]);
  let named = $state('');
  const choice = $derived(chooseApps(profile, profiles, taken, named));
  let onlyOwnHotkeys = $state(untrack(() => profile.onlyOwnHotkeys));

  const before = $derived(
    outranked({ titleWords: profile.titleWords, apps: choice.apps }, profiles),
  );
  /** Names each once: a profile is here as it was saved and as it is being edited. */
  const yours = (some: readonly Profile[]) => {
    const names = [...new Set(some.map(({ name }) => `“${name}”`))];
    const all = new Intl.ListFormat('en-GB').format(names);
    return `your ${names.length > 1 ? 'profiles' : 'profile'} ${all}`;
  };

  let dialog = $state<HTMLDialogElement>();
  onMount(() => dialog?.showModal());

  /** Gives the focus back to where it was, which only happens while it is on the page. */
  export function close() {
    dialog?.close();
  }

  function add() {
    const bindings = profile.bindings.map((binding, index) => ({
      ...binding,
      enabled: on[index] === true,
    }));
    const apps = [...choice.apps];
    // It would mean something as soon as the profile gets an app.
    const alone = onlyOwnHotkeys && apps.length > 0;
    onadd({ profile: { ...profile, apps, onlyOwnHotkeys: alone, bindings }, macros, scenes });
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="import-title"
  oncancel={(event) => {
    event.preventDefault();
    oncancel();
  }}
>
  <h2 id="import-title">Add the profile “{visible(profile.name)}”?</h2>
  <p class="muted">
    Nothing has been added yet. Look through what it does first, above all when you do not know who
    made it.
  </p>

  <h3>Apps</h3>
  {#each profile.apps as app (app)}
    {@const owners = ownersOf(app, profile.titleWords, profiles)}
    {#if owners.length}
      <label class="check">
        <input type="checkbox" value={app} bind:group={taken} />
        Take {visible(app)} from {yours(owners)}
      </label>
    {:else}
      <p>{visible(app)}</p>
    {/if}
  {:else}
    {#if !profile.titleWords.length}
      <p>
        It is for every app{choice.needsApp ? ', and you have a profile for that already.' : '.'}
      </p>
    {/if}
  {/each}
  {#if profile.titleWords.length}
    <p>
      Only in windows with {listed(profile.titleWords, ' or ')} in the title.
      {#if before.length}There it goes before {yours(before)}.{/if}
    </p>
  {/if}
  {#if choice.needsApp}
    <div class="named">
      <label for="named-app">App it is for</label>
      <AppField
        id="named-app"
        bind:value={named}
        apps={references.apps}
        fills="program"
        recent={recentApps}
        placeholder="App or program, e.g. Word or code.exe"
      />
    </div>
  {/if}

  {#if profile.onlyOwnHotkeys && (choice.apps.length || choice.needsApp)}
    <h3>Your own hotkeys rest there</h3>
    <label class="check">
      <input type="checkbox" bind:checked={onlyOwnHotkeys} />
      Only this profile's hotkeys
    </label>
    <p class="muted">
      While it is in use, the hotkeys you have for every app and your text shortcuts do not work.
      Untick it to keep them.
    </p>
  {/if}

  {#each GROUPS as { kind, title, hint } (kind)}
    {@const items = hotkeys.filter((hotkey) => hotkey.kind === kind)}
    {#if items.length}
      <h3>{title}</h3>
      {#if hint}<p class="muted">{hint}</p>{/if}
      <ul aria-label={title}>
        {#each items as { trigger, index, how, doings } (index)}
          <li>
            <label class="check">
              <input type="checkbox" bind:checked={on[index]} />
              <strong>{visible(trigger)}</strong>
              <span class="muted">{how}</span>
            </label>
            {#each doings as { verb, what }, place (place)}
              <div class="doing">
                {#if verb}{verb} <code>{visible(what)}</code>{:else}{visible(what)}{/if}
              </div>
            {/each}
          </li>
        {/each}
      </ul>
    {/if}
  {/each}

  {#if extras.length}
    <h3>Comes with it</h3>
    <ul aria-label="Comes with it">
      {#each extras as extra (extra)}<li>{extra}</li>{/each}
    </ul>
  {/if}
  {#if leftOut.length}
    <h3>Left out</h3>
    <ul aria-label="Left out">
      {#each leftOut as why, index (index)}<li>{visible(why)}</li>{/each}
    </ul>
  {/if}

  {#if problem || choice.problem}
    <p class="error-text" role="alert">{problem || choice.problem}</p>
  {/if}
  <div class="buttons">
    <button class="btn" onclick={oncancel}>Cancel</button>
    <button class="btn btn-primary" disabled={choice.problem !== null} onclick={add}>
      Add profile
    </button>
  </div>
</dialog>

<style>
  dialog {
    width: min(620px, calc(100vw - 2rem));
    max-height: calc(100vh - 2rem);
    padding: 1.4rem 1.5rem 1.2rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
    overflow-y: auto;
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.5);
  }

  h3 {
    margin: 1.1rem 0 0.4rem;
    font-size: 0.95rem;
  }

  p {
    margin: 0 0 0.4rem;
    overflow-wrap: anywhere;
  }

  ul {
    display: grid;
    gap: 0.5rem;
    margin: 0;
    padding: 0;
    list-style: none;
    overflow-wrap: anywhere;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }

  .check strong {
    min-width: 0;
  }

  .doing {
    margin: 0.2rem 0 0 1.4rem;
    font-size: 0.9rem;
  }

  /* Blanks and line breaks as they are, so nothing hides behind them. */
  code {
    unicode-bidi: isolate;
    white-space: pre-wrap;
  }

  .named {
    display: grid;
    gap: 0.3rem;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.2rem;
  }
</style>
