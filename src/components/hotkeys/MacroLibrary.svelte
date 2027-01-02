<script lang="ts">
  import AddAction from './AddAction.svelte';
  import EntryLine from './EntryLine.svelte';
  import { macroText } from '$lib/macros/recorder';
  import type { References } from '$lib/profiles/actions';
  import { short } from '$lib/profiles/check';
  import type { Macro } from '$lib/profiles/model';
  import { deleteAndOffer } from '$lib/state/delete';
  import { goThroughLines, type Folds } from '$lib/state/folds.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    store: ProfilesStore;
    folds: Folds<Macro>;
    /** What actions in a macro can refer to. */
    references: References;
    toasts: ToastStore;
  }

  let { store, folds, references, toasts }: Props = $props();
  let recording = $state.raw<Macro | null>(null);
  const boxes = $state<(HTMLTextAreaElement | undefined)[]>([]);

  function record(event: KeyboardEvent, macro: Macro) {
    event.preventDefault();
    if (!event.repeat) macro.text += macroText(event);
  }

  /** Puts an action where the cursor is, or was last. */
  function insert(text: string, macro: Macro, index: number) {
    const box = boxes[index];
    if (!box) return;
    box.setRangeText(text, box.selectionStart, box.selectionEnd, 'end');
    macro.text = box.value;
  }

  const count = (all: readonly unknown[], what: string) =>
    all.length ? [`${all.length} ${what}${all.length === 1 ? '' : 's'}`] : [];

  function uses(macro: Macro): string {
    const { hotkeys, rules } = store.playing(macro);
    const by = [...count(hotkeys, 'hotkey'), ...count(rules, 'automation')];
    return by.length ? `Played by ${by.join(' and ')}` : 'No hotkey plays it';
  }

  function remove(macro: Macro, index: number) {
    const { hotkeys, rules } = store.playing(macro);
    const players = [...count(hotkeys, 'hotkey'), ...count(rules, 'automation')].join(' and ');
    const verb = hotkeys.length + rules.length === 1 ? 'does' : 'do';
    const so = players && ` ${players} that played it ${verb} nothing now.`;
    void folds.remove(macro, () =>
      deleteAndOffer(store, toasts, {
        said: `Deleted the macro “${macro.name}”.${so}`,
        change: () => store.macros.splice(index, 1),
        show: () => folds.goTo(store.macros[index]),
      }),
    );
  }
</script>

{#snippet editor(macro: Macro, index: number)}
  <div class="macro">
    <div class="row">
      <input
        type="text"
        aria-label="Macro name"
        value={macro.name}
        oninput={(event) => store.renameMacro(macro, event.currentTarget.value)}
      />
      <button
        class="btn btn-sm"
        aria-label="Record {macro.name}"
        aria-pressed={recording === macro}
        onclick={() => (recording = recording === macro ? null : macro)}
      >
        {recording === macro ? 'Stop' : 'Record'}
      </button>
      <button
        class="btn btn-ghost btn-sm"
        aria-label="Delete {macro.name}"
        onclick={() => remove(macro, index)}
      >
        Delete
      </button>
    </div>
    {#if recording === macro}
      <!-- svelte-ignore a11y_autofocus -->
      <textarea
        class="recording"
        rows="2"
        readonly
        autofocus
        aria-label="Recording {macro.name}"
        placeholder="Type what the macro should do, then press Stop"
        value={macro.text}
        onkeydown={(event) => record(event, macro)}></textarea>
    {:else}
      <textarea
        rows="2"
        spellcheck="false"
        aria-label="What {macro.name} types"
        placeholder={'Text and keys, e.g. Kind regards{KC_ENT}'}
        bind:this={boxes[index]}
        bind:value={macro.text}></textarea>
      <AddAction name={macro.name} {references} onadd={(text) => insert(text, macro, index)} />
    {/if}
  </div>
{/snippet}

{#if store.macros.length}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul aria-label="Your computer macros" onkeydown={goThroughLines}>
    {#each store.macros as macro, index (macro)}
      <EntryLine
        entry={macro}
        {folds}
        name="macro {macro.name}"
        matter={store.matters.of(macro)}
        note={uses(macro)}
      >
        {#snippet line()}
          <strong>{macro.name || 'Unnamed'}</strong> <span>{short(macro.text)}</span>
        {/snippet}
        {#snippet form()}{@render editor(macro, index)}{/snippet}
      </EntryLine>
    {/each}
  </ul>
{:else}
  <p class="muted">
    No computer macros yet. One macro can be played by hotkeys of several profiles.
  </p>
{/if}
<button
  class="btn btn-sm add"
  {@attach folds.endAt}
  onclick={() => void folds.enter(store.addMacro())}
>
  New macro
</button>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .macro {
    display: grid;
    gap: 0.4rem;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  textarea {
    width: 100%;
  }

  .recording {
    border-color: var(--danger);
    box-shadow: 0 0 0 2px var(--danger-soft);
  }

  .add {
    margin-top: 0.8rem;
  }
</style>
