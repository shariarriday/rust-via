<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { CARDS } from './OnThisTab.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import { HotkeyTrial } from '$lib/state/trial.svelte';

  // A box in which the hotkeys work, although this window is in front.
  interface Props {
    store: ProfilesStore;
  }

  let { store }: Props = $props();
  const trial = untrack(() => new HotkeyTrial((profile) => store.tryHotkeys(profile)));
  let chosen = $state('');
  let box = $state<HTMLTextAreaElement>();
  const working = $derived(store.working);
  const profile = $derived(working.find(({ name }) => name === chosen) ?? working[0]);
  const paused = $derived(store.status?.paused ?? false);

  /** Goes into the box, to try the hotkeys of a profile. */
  export function enter(name: string) {
    chosen = name;
    box?.focus();
  }

  // A box that goes away does not say that it loses the focus.
  onDestroy(trial.stop);
</script>

<section class="card" aria-label="Try them here">
  <div class="card-head">
    <h2 id={CARDS.trying} tabindex="-1">Try them here</h2>
    <p>
      Hotkeys rest in this window, but not while you are in this box. What they do is real: they
      close windows, quit programs, lock the computer and run commands.
    </p>
  </div>
  {#if store.status?.pinned}
    <p class="muted">You stay with {store.status.profile}, so its hotkeys work here, too.</p>
  {:else if working.length > 1}
    <label>
      With the hotkeys of
      <select value={profile?.name} onchange={(event) => (chosen = event.currentTarget.value)}>
        {#each working as option, index (index)}
          <option value={option.name}>
            {option.name}{option.apps.length ? '' : ' (every app)'}
          </option>
        {/each}
      </select>
    </label>
  {/if}
  <textarea
    rows="2"
    aria-label="Box to try hotkeys in"
    aria-describedby="leave-the-box"
    placeholder="Click here, then press a hotkey."
    disabled={!profile}
    bind:this={box}
    onfocus={() => profile && trial.start(profile.name)}
    onblur={trial.stop}></textarea>
  <p id="leave-the-box" class="muted">Tab leaves the box. If Tab is a hotkey, Shift+Tab does.</p>
  <p role="status" class:error-text={trial.problem}>
    {#if paused}
      Hotkeys are paused. Turn off Pause in the Profiles tab to try them.
    {:else if trial.problem}
      {trial.problem}
    {:else if trial.works}
      Hotkeys work now. They rest again when you leave this box.
    {:else}
      Hotkeys rest.
    {/if}
  </p>
</section>

<style>
  textarea {
    display: block;
    width: 100%;
    margin: 0.6rem 0;
  }

  p:last-child {
    margin-bottom: 0;
  }
</style>
