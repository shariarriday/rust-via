<script lang="ts">
  import { madeAt } from '$lib/backup/history';
  import type { KeyChange, KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { LostKeysStore, Offer } from '$lib/state/lost-keys.svelte';

  interface Props {
    store: LostKeysStore;
    offer: Offer;
    controller: KeyboardController;
  }

  let { store, offer, controller }: Props = $props();

  const { keys, macros, layoutOptions } = $derived(offer.lost);
  const macroNames = $derived(macros?.flatMap((macro, i) => (macro.length ? [`M${i}`] : [])) ?? []);
  const layers = $derived([...new Set(keys.map(({ layer }) => layer))]);

  const count = (number: number, what: string) => `${number} ${what}${number === 1 ? '' : 's'}`;
  const gone = $derived(
    new Intl.ListFormat('en-GB').format(
      [
        keys.length > 0 && count(keys.length, 'key'),
        macroNames.length > 0 && count(macroNames.length, 'macro'),
        layoutOptions !== null && 'the layout options',
      ].filter((what) => what !== false),
    ),
  );

  /** What a keycode does, without its name. */
  const tell = (code: number) => controller.codec?.describe(code).title.replace(/^\S+: /, '') ?? '';
  const codeAt = ({ layer, row, col }: KeyChange) => controller.keymap[layer]?.[row]?.[col] ?? 0;
</script>

<section class="card" aria-labelledby="reset-title">
  {#if offer.cutOff}
    <h2 id="reset-title">Put back the rest of your keymap?</h2>
    <p>
      Putting back the copy from {madeAt(offer.point)} was cut off. Still to come: {gone}.
      {#if macroNames.length}Until then, the keyboard may play no macros at all.{/if}
    </p>
  {:else}
    <h2 id="reset-title">Was your keymap reset?</h2>
    <p>
      The copy from {madeAt(offer.point)} has {gone} that the keyboard no longer has. An update of its
      firmware does that, but another program can do it, too.
    </p>
  {/if}
  <details>
    <summary>What would come back</summary>
    {#each layers as layer (layer)}
      <h3>{controller.model.layerTitle(layer)}</h3>
      <ul>
        {#each keys.filter((key) => key.layer === layer) as key (`${key.row},${key.col}`)}
          <li>{tell(codeAt(key))} → {tell(key.keycode)}</li>
        {/each}
      </ul>
    {/each}
    {#if macroNames.length}
      <h3>Macros</h3>
      <p>{macroNames.join(', ')}</p>
    {/if}
  </details>
  <p class="muted">
    Nothing else is written, and how it is now is kept under Restore points first. The app cannot
    always tell two keyboards of the same model apart: if this is another one, keep it as it is.
  </p>
  <div class="row">
    <button class="btn" disabled={store.busy} onclick={() => store.keep()}>Keep it as it is</button>
    <button class="btn btn-primary" disabled={store.busy} onclick={() => store.putBack()}>
      Put it back
    </button>
  </div>
</section>

<style>
  .card {
    margin-bottom: 1.4rem;
  }

  details {
    margin-bottom: 0.9rem;
  }

  h3 {
    margin: 0.8rem 0 0.3rem;
    font-size: 0.92rem;
  }

  ul {
    margin: 0;
    padding-left: 1.2rem;
    columns: 16rem;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 0.6rem;
  }
</style>
