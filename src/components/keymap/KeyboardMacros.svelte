<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { SvelteSet } from 'svelte/reactivity';
  import Icon from '../common/Icon.svelte';
  import EntryLine from '../hotkeys/EntryLine.svelte';
  import type { Position } from '$lib/keycodes/check';
  import type { KeycodeCodec } from '$lib/keycodes/codec';
  import { supportsMacroDelays } from '$lib/macros/buffer';
  import type { Player } from '$lib/macros/players';
  import type { MacroAction } from '$lib/macros/types';
  import { tellMacro } from '$lib/macros/words';
  import { keyInWords } from '$lib/profiles/actions';
  import { short } from '$lib/profiles/check';
  import { deleteAndOffer } from '$lib/state/delete';
  import { Folds, goThroughLines } from '$lib/state/folds.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import { occasions } from '$lib/state/occasions';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  // The macros in the keyboard, folded away until somebody needs them. They save themselves
  // once the user is done with one.
  interface Props {
    controller: KeyboardController;
    toasts: ToastStore;
    /** The keys that play each. */
    players: ReadonlyMap<number, readonly Player[]>;
    /** There are macros of the computer, too. */
    hasOthers: boolean;
    /** Shows a key. */
    onkey: (key: Position & { readonly layer: number }) => void;
  }

  let { controller, toasts, players, hasOthers, onkey }: Props = $props();
  const id = $props.id();
  const memory = $derived(controller.macroMemory);
  const codec = $derived(controller.codec as KeycodeCodec);

  /** A macro is known by its number. An object for each keeps what is unfolded. */
  interface Slot {
    readonly index: number;
  }
  const slots: readonly Slot[] = $derived(
    Array.from({ length: memory.count }, (_, index) => ({ index })),
  );
  /** Empty ones that the user wants to write. */
  const begun = new SvelteSet<number>();
  const shown = $derived(slots.filter(({ index }) => memory.has(index) || begun.has(index)));
  const free = $derived(slots.find((slot) => !shown.includes(slot) && !players.has(slot.index)));
  const next = $derived(free ?? slots.find((slot) => !shown.includes(slot)));
  const folds = new Folds<Slot>(() => shown);
  const needsLook = $derived(memory.cutOff || memory.problem !== '' || memory.amiss.length > 0);
  /** What cannot be saved, for screen readers. That something is saved is not worth a word. */
  const unsaved = $derived(
    memory.amiss.length
      ? `Not saved: ${memory.amiss.map((index) => `M${index}`).join(', ')}.`
      : memory.problem && 'The keyboard macros could not be saved.',
  );
  let open = $state(untrack(() => needsLook));
  const boxes = $state<(HTMLTextAreaElement | undefined)[]>([]);
  let insertKey = $state('KC_ENT');

  const delays = $derived(supportsMacroDelays(codec.protocolVersion));
  const basicKeys = $derived(
    (codec.categories().find((category) => category.id === 'basic')?.items ?? []).filter(
      (item) => item.code >= 0x04 && item.code <= 0xff,
    ),
  );

  /** Unfolds one, for somebody who wants to write it. */
  export async function enter(index: number) {
    const slot = slots[index];
    if (!slot) return;
    open = true;
    begun.add(index);
    await tick();
    await folds.enter(slot);
  }

  /** Something was undone in one of these, which nobody should have to look for. */
  export function unfold() {
    open = true;
  }

  const inWords = (actions: readonly MacroAction[] = []) =>
    short(tellMacro(actions, (code) => keyInWords(codec.format(code))));

  /** What a macro does, or the text of one that is not saved. */
  const tell = (index: number) =>
    (memory.matterOf(index) ? short(memory.textOf(index)) : inWords(memory.actionsOf(index))) ||
    (memory.hasMore(index) ? 'Codes that the app cannot read' : 'Empty');

  const namesOf = (index: number) =>
    new Intl.ListFormat('en-GB').format((players.get(index) ?? []).map(({ name }) => name));

  function type(index: number, text: string) {
    // Its line stays when it is emptied: what is below must not move while it is clicked.
    begun.add(index);
    memory.type(index, text);
  }

  /** Puts text where the cursor is, or was last. */
  function insert(text: string, index: number) {
    const box = boxes[index];
    if (!box) return;
    box.setRangeText(text, box.selectionStart, box.selectionEnd, 'end');
    // As if it had been typed there.
    box.dispatchEvent(new InputEvent('input', { bubbles: true }));
    box.focus();
  }

  /** What is being typed is known already. */
  const keeper = { hold: () => {}, done: () => memory.done() };
  const edits = {
    step: (change: () => void) => change(),
    undo: () => controller.undo(),
    onNextStep: (passed: () => void) => controller.onNextStep(passed),
  };

  function remove(removed: readonly Slot[], said: string) {
    const [first] = removed;
    if (!first) return;
    const indexes = removed.map(({ index }) => index);
    const change = () => {
      memory.remove(indexes);
      indexes.forEach((index) => begun.delete(index));
    };
    const isThere = ({ index }: Slot) =>
      memory.textOf(index) || memory.all[index]?.length || memory.hasMore(index);
    void folds.remove(first, () =>
      // There is nothing to have back of one that was never written.
      removed.some(isThere)
        ? deleteAndOffer(edits, toasts, { said, change, show: () => folds.goTo(first) })
        : change(),
    );
  }

  function removeOne(slot: Slot) {
    const names = namesOf(slot.index);
    const so =
      names && ` ${names} ${players.get(slot.index)!.length === 1 ? 'does' : 'do'} nothing now.`;
    remove([slot], `Deleted the keyboard macro M${slot.index}.${so}`);
  }
</script>

{#snippet editor(slot: Slot)}
  {@const { index } = slot}
  <div class="macro">
    <textarea
      rows="3"
      spellcheck="false"
      aria-label="What M{index} types"
      placeholder={'Text and keys, e.g. Kind regards{KC_ENT}'}
      bind:this={boxes[index]}
      value={memory.textOf(index)}
      aria-describedby={memory.hasMore(index) ? `${id}-more-${index}` : undefined}
      oninput={(event) => type(index, event.currentTarget.value)}></textarea>
    {#if memory.hasMore(index)}
      <p id="{id}-more-{index}" class="error-text">
        This macro also has codes that the app cannot read. They are gone once you change it, and
        backups do not have them.
      </p>
    {/if}
    {#if memory.matterOf(index)}
      <p class="muted">
        The keyboard goes on with what it had: {inWords(memory.all[index]) || 'nothing'}.
        {#if memory.rests(index)}
          <button class="btn btn-sm" onclick={() => void memory.saveAfterAll(index)}>
            Save what was typed
          </button>
        {/if}
      </p>
    {/if}
    <div class="row">
      <select aria-label="Key to insert" bind:value={insertKey}>
        {#each basicKeys as item (item.code)}
          <option value={item.name}>{item.name} — {item.label}</option>
        {/each}
      </select>
      <button class="btn btn-sm" onclick={() => insert(`{${insertKey}}`, index)}>Insert key</button>
      {#if delays}
        <button class="btn btn-sm" onclick={() => insert('{100}', index)}>
          Insert 100 ms delay
        </button>
      {/if}
      <button
        class="btn btn-ghost btn-sm"
        aria-label="Delete M{index}"
        onclick={() => removeOne(slot)}
      >
        Delete
      </button>
    </div>
    <div class="row">
      {#each players.get(index) ?? [] as player (`${player.layer},${player.row},${player.col}`)}
        <button class="btn btn-ghost btn-sm" onclick={() => onkey(player)}>
          Show {player.name}
        </button>
      {:else}
        <span class="muted">
          To play it, select a key above and choose M{index} under “Keyboard macros”.
        </span>
      {/each}
    </div>
  </div>
{/snippet}

<section class="card" aria-label="Keyboard macros" {@attach occasions(keeper)}>
  <div class="card-head">
    <h2>
      <button
        class="fold"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        onclick={() => (open = !open)}
      >
        <span class="arrow" class:open><Icon name="down" size={14} /></span>
        <Icon name="macros" /> Keyboard macros
      </button>
    </h2>
    <span class="muted">{shown.length ? `${shown.length} of ${memory.count}` : 'None yet'}</span>
    {#if needsLook && !open}<span class="error-text">Needs a look</span>{/if}
    <span class="sr-only" role="status">{unsaved}</span>
    <p>
      {#if hasOthers}
        The keyboard types these by itself, also on other computers; computer macros, in the Hotkeys
        tab, can do more, but only on this computer while the app runs.
      {:else}
        The keyboard types these by itself, also on other computers and without this app.
      {/if}
    </p>
  </div>
  {#if open}
    <div {id}>
      {#if memory.cutOff}
        <div class="cut-off" role="alert">
          <p>
            Writing these was cut off, by another program or as a cable was pulled. What is here may
            be half of them, and the keyboard plays none. Look them through: it plays them again
            once you change one, or say that they are right.
          </p>
          {#if memory.canFinish}
            <p>
              This app was writing macros to a keyboard like this one when that was cut off. If it
              was this one, it can write them again.
            </p>
            <button class="btn btn-sm" onclick={() => void memory.finish()}>
              Write them again
            </button>
          {/if}
          <button class="btn btn-sm" onclick={() => void memory.useAsTheyAre()}>
            {memory.canFinish ? 'Leave it empty' : 'They are right'}
          </button>
        </div>
      {/if}
      {#if shown.length}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <ul aria-label="Your keyboard macros" onkeydown={goThroughLines}>
          {#each shown as slot (slot.index)}
            {@const { index } = slot}
            {@const matter = memory.matterOf(index)}
            <EntryLine
              entry={slot}
              {folds}
              name="macro M{index}"
              matter={matter ? { unfinished: false, text: matter.replace(/\.$/, '') } : null}
              wrong="Not saved"
              note={players.has(index) ? `Played by ${namesOf(index)}` : 'No key plays it'}
            >
              {#snippet line()}<strong>M{index}</strong> <span>{tell(index)}</span>{/snippet}
              {#snippet form()}{@render editor(slot)}{/snippet}
            </EntryLine>
          {/each}
        </ul>
      {/if}
      <div class="row end">
        <button
          class="btn btn-sm"
          disabled={!next}
          title={next ? undefined : `The keyboard has room for ${memory.count} macros`}
          {@attach folds.endAt}
          onclick={() => next && void enter(next.index)}
        >
          New macro
        </button>
        {#if shown.length > 1}
          <button
            class="btn btn-ghost btn-sm"
            onclick={() => remove(shown, 'Deleted every macro in the keyboard.')}
          >
            Delete all
          </button>
        {/if}
        <details>
          <summary>How to write one</summary>
          <ul class="syntax">
            <li><code>Hello</code> types text (ASCII only)</li>
            <li><code>{'{KC_ENT}'}</code> taps a key</li>
            <li><code>{'{KC_LCTL,KC_C}'}</code> presses keys together (chord)</li>
            <li>
              <code>{'{+KC_LSFT}'}</code> / <code>{'{-KC_LSFT}'}</code> holds / releases a key
            </li>
            {#if delays}<li><code>{'{250}'}</code> waits 250 ms (up to 9999)</li>{/if}
            <li><code>\{'{'}</code> types a literal <code>{'{'}</code></li>
          </ul>
        </details>
      </div>
      <p class="saved muted">
        {#if memory.problem}
          <span class="error-text">
            Could not save: {memory.problem} The keyboard may play no macros until that is done.
          </span>
          <button class="btn btn-sm" onclick={() => void memory.done()}>Try again</button>
        {:else if memory.waits}
          Saves when you leave this macro.
        {:else if memory.dirty}
          Saving…
        {:else if memory.amiss.length}
          Saved on the keyboard, except {memory.amiss.map((index) => `M${index}`).join(', ')}.
        {:else}
          Saved on the keyboard.
        {/if}
        <span>{memory.used} of {memory.size} bytes used</span>
      </p>
    </div>
  {/if}
</section>

<style>
  .fold {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .arrow {
    display: inline-flex;
    transform: rotate(-90deg);
  }

  .arrow.open {
    transform: none;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .macro {
    display: grid;
    gap: 0.5rem;
  }

  .macro p {
    margin: 0;
    font-size: 0.88rem;
    overflow-wrap: anywhere;
  }

  textarea {
    width: 100%;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
    font-size: 0.88rem;
  }

  .row select {
    max-width: 100%;
  }

  .end {
    align-items: baseline;
    margin-top: 0.8rem;
  }

  summary {
    cursor: pointer;
  }

  .syntax {
    margin-top: 0.5rem;
    padding-left: 1.2rem;
    list-style: disc;
  }

  .cut-off {
    margin-bottom: 0.8rem;
  }

  .cut-off p {
    margin: 0 0 0.5rem;
    color: var(--danger);
  }

  .saved {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.3rem 1rem;
    margin: 0.8rem 0 0;
    font-size: 0.88rem;
  }
</style>
