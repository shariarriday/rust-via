<script lang="ts">
  import BindingEditor from '../profiles/BindingEditor.svelte';
  import EntryLine from './EntryLine.svelte';
  import type { References } from '$lib/profiles/actions';
  import { short } from '$lib/profiles/check';
  import { readHotkey, remarkOn, type Hotkey } from '$lib/profiles/hotkeys';
  import { describeUse, type Binding, type Profile } from '$lib/profiles/model';
  import { goThroughLines, type Folds } from '$lib/state/folds.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';

  // The hotkeys that are shown, by profile, as one list for the keyboard.
  interface Props {
    store: ProfilesStore;
    hotkeys: readonly Hotkey[];
    folds: Folds<Binding>;
    references: References;
    /** The user is at work on one. */
    onedit: (binding: Binding) => void;
  }

  let { store, hotkeys, folds, references, onedit }: Props = $props();
  const groups = $derived(
    store.profiles
      .map((profile) => ({ profile, own: hotkeys.filter((one) => one.profile === profile) }))
      .filter(({ own }) => own.length),
  );
  const nameOf = (profile: Profile) => profile.name || 'Unnamed';
  const removed = (profile: Profile, binding: Binding) => () =>
    profile.bindings.splice(profile.bindings.indexOf(binding), 1);
</script>

<div role="presentation" onkeydown={goThroughLines}>
  {#each groups as { profile, own } (profile)}
    {#if store.profiles.length > 1}
      <h3>{nameOf(profile)} <span class="muted">{describeUse(profile)}</span></h3>
    {/if}
    <ul aria-label="Hotkeys of {nameOf(profile)}">
      {#each own as hotkey (hotkey.binding)}
        {@const { binding, index, note } = hotkey}
        {@const { keys, how, what } = readHotkey(binding, references)}
        <EntryLine
          entry={binding}
          {folds}
          name="hotkey {keys || 'without keys'}"
          matter={store.matters.of(binding)}
          note={remarkOn(hotkey, references)}
          clash={note?.clash}
          bind:enabled={binding.enabled}
        >
          {#snippet line()}
            {#if keys}<kbd class="key">{keys}</kbd>{:else}<span class="muted">
                No keys yet
              </span>{/if}
            {#if how}<span class="muted">{how}</span>{/if}
            <span>{short(what)}</span>
          {/snippet}
          {#snippet form()}
            <div role="presentation" onfocusin={() => onedit(binding)}>
              <BindingEditor
                bind:binding={profile.bindings[index]!}
                name={keys || 'without keys'}
                {references}
                onremove={() => void folds.remove(binding, removed(profile, binding))}
              />
            </div>
          {/snippet}
        </EntryLine>
      {/each}
    </ul>
  {/each}
</div>
{#if hotkeys.length > 1}
  <p class="muted hint">Up and Down go from line to line, and Enter unfolds one.</p>
{/if}

<style>
  h3 {
    margin: 1.1rem 0 0.2rem;
  }

  h3 .muted {
    margin-left: 0.4rem;
    font-size: 0.85rem;
    font-weight: 400;
    overflow-wrap: anywhere;
  }

  .hint {
    margin: 0.5rem 0 0;
    font-size: 0.85rem;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
</style>
