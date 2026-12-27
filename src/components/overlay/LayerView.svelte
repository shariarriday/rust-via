<script lang="ts">
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import type { LayoutKey } from '$lib/definition/types';
  import { TRANSPARENT } from '$lib/keycodes/codec';
  import { describeHotkeys } from '$lib/profiles/hotkeys';
  import type { Board, OverlayStore } from '$lib/state/overlay.svelte';

  // What every key does on the layer whose key is held.
  interface Props {
    store: OverlayStore;
    board: Board;
    title: string;
  }

  let { store, board, title }: Props = $props();

  /** Whether the layer has nothing there, and the keycode that counts. */
  function look({ row, col }: LayoutKey) {
    const codes = [board.keys, ...board.below].map((layer) => layer[row]?.[col] ?? 0);
    const code = codes.find((code) => code !== TRANSPARENT) ?? 0;
    return { empty: codes[0] === TRANSPARENT, code };
  }
</script>

<KeyboardView layout={board.layout} label={title}>
  {#snippet key(k, box)}
    {@const { empty, code } = look(k)}
    {@const legend = board.codec.describe(code)}
    {@const hotkeys = describeHotkeys(store.on(code).alone, store.references)}
    <div class:below={empty}>
      <KeyCap
        {box}
        main={hotkeys || legend.main}
        top={hotkeys ? '' : legend.top}
        title={hotkeys || legend.title}
        kind={empty ? 'plain' : hotkeys ? 'macro' : legend.kind}
      />
    </div>
  {/snippet}
</KeyboardView>

<style>
  /* The key of a layer below shows through. */
  .below {
    opacity: 0.35;
  }
</style>
