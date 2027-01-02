<script lang="ts">
  import BindingEditor from '../profiles/BindingEditor.svelte';
  import EntryLine from './EntryLine.svelte';
  import type { References } from '$lib/profiles/actions';
  import { short } from '$lib/profiles/check';
  import { readHotkey, remarkOn, type Hotkey } from '$lib/profiles/hotkeys';
  import { describeUse, type Binding, type Matter, type Profile } from '$lib/profiles/model';
  import { deleteAndOffer } from '$lib/state/delete';
  import { goThroughLines, type Folds } from '$lib/state/folds.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  // The hotkeys that are shown, by profile, as one list for the keyboard.
  interface Props {
    store: ProfilesStore;
    toasts: ToastStore;
    hotkeys: readonly Hotkey[];
    folds: Folds<Binding>;
    references: References;
    /** The user is at work on one. */
    onedit: (binding: Binding) => void;
  }

  let { store, toasts, hotkeys, folds, references, onedit }: Props = $props();
  const groups = $derived(
    store.profiles
      .map((profile) => ({ profile, own: hotkeys.filter((one) => one.profile === profile) }))
      .filter(({ own }) => own.length),
  );
  const nameOf = (profile: Profile) => profile.name || 'Unnamed';
  const removed = (profile: Profile, binding: Binding) => () => {
    const at = profile.bindings.indexOf(binding);
    deleteAndOffer(store, toasts, {
      said: `Deleted the hotkey${binding.trigger.trim() && ` ${binding.trigger.trim()}`}.`,
      change: () => profile.bindings.splice(at, 1),
      show: () => {
        const back = profile.bindings[at];
        // Also when it is not among those that were looked for meanwhile.
        if (back) onedit(back);
        return folds.goTo(back);
      },
    });
  };

  /** Why it is not at work, and what else there is to know. */
  function tell(hotkey: Hotkey): { matter: Matter | null; note: string | null } {
    const { binding, note } = hotkey;
    const matter = store.matters.of(binding);
    const remark = remarkOn(hotkey, references);
    if (!matter || matter.unfinished) return { matter, note: remark };
    // Who has its keys says more than that they are taken, and everything else says it again.
    const isTaken = remark && note?.other?.when === binding.when;
    return { matter: isTaken ? { ...matter, text: remark } : matter, note: null };
  }
</script>

<div role="presentation" onkeydown={goThroughLines}>
  {#each groups as { profile, own } (profile)}
    {#if store.profiles.length > 1}
      {@const aside = store.matters.of(profile)}
      <h3>
        {nameOf(profile)}
        <span class="muted">{aside ? `not active: ${aside.text}` : describeUse(profile)}</span>
      </h3>
    {/if}
    <ul aria-label="Hotkeys of {nameOf(profile)}">
      {#each own as hotkey (hotkey.binding)}
        {@const { binding, index } = hotkey}
        {@const { keys, how, what } = readHotkey(binding, references)}
        <EntryLine
          entry={binding}
          {folds}
          name="hotkey {keys || 'without keys'}"
          {...tell(hotkey)}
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
