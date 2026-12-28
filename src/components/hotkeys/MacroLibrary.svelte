<script lang="ts">
  import AddAction from './AddAction.svelte';
  import { macroText } from '$lib/macros/recorder';
  import type { References } from '$lib/profiles/actions';
  import type { ConfirmStore } from '$lib/state/confirm.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { Macro } from '$lib/profiles/model';

  interface Props {
    store: ProfilesStore;
    /** What actions in a macro can refer to. */
    references: References;
    confirm: ConfirmStore;
  }

  let { store, references, confirm }: Props = $props();
  let recording = $state(-1);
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

  async function remove(macro: Macro, index: number) {
    const { hotkeys, rules } = store.playing(macro);
    const ok =
      hotkeys.length + rules.length === 0 ||
      (await confirm.ask({
        title: `Delete "${macro.name}"?`,
        message: `${uses(macro)}. Give what plays it something else to do before you save.`,
        confirmLabel: 'Delete macro',
        danger: true,
      }));
    if (ok) store.macros.splice(index, 1);
  }
</script>

{#each store.macros as macro, index (index)}
  <div class="macro">
    <div class="row">
      <input
        type="text"
        aria-label="Macro name"
        value={macro.name}
        oninput={(event) => store.renameMacro(macro, event.currentTarget.value)}
      />
      <span class="muted uses">{uses(macro)}</span>
      <button
        class="btn btn-sm"
        aria-label="Record {macro.name}"
        aria-pressed={recording === index}
        onclick={() => (recording = recording === index ? -1 : index)}
      >
        {recording === index ? 'Stop' : 'Record'}
      </button>
      <button
        class="btn btn-ghost btn-sm"
        aria-label="Delete {macro.name}"
        onclick={() => remove(macro, index)}
      >
        Delete
      </button>
    </div>
    {#if recording === index}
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
{:else}
  <p class="muted">
    No computer macros yet. One macro can be played by hotkeys of several profiles.
  </p>
{/each}
<button class="btn btn-sm add" onclick={() => store.addMacro()}>New macro</button>

<style>
  .macro {
    display: grid;
    gap: 0.4rem;
    padding: 0.7rem 0;
    border-bottom: 1px solid var(--border);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }

  .uses {
    flex: 1;
    font-size: 0.85rem;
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
