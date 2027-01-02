<script lang="ts">
  import type { Undoable } from '$lib/state/edits.svelte';

  // Goes back and forth in what was edited, also with Ctrl+Z, and Ctrl+Y or Ctrl+Shift+Z.
  interface Props {
    of: Undoable;
    /** Leaves the keys to somebody else. */
    withoutKeys?: boolean;
  }

  let { of, withoutKeys = false }: Props = $props();

  /** Where the keys undo what was typed there, which is up to the browser. */
  const TEXT =
    'textarea, input:not([type="checkbox"], [type="radio"], [type="range"], [type="color"])';

  function onkeydown(event: KeyboardEvent) {
    if (withoutKeys || event.defaultPrevented) return;
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    const key = event.key.toLowerCase();
    if (key !== 'z' && key !== 'y') return;
    if (event.target instanceof Element && event.target.closest(TEXT)) return;
    // What is behind a question stays as it is.
    if (document.querySelector('dialog[open]')) return;
    event.preventDefault();
    if (key === 'z' && !event.shiftKey) of.undo();
    else of.redo();
  }
</script>

<svelte:window {onkeydown} />

<button class="btn btn-sm" title="Undo (Ctrl+Z)" disabled={!of.canUndo} onclick={() => of.undo()}>
  Undo
</button>
<button class="btn btn-sm" title="Redo (Ctrl+Y)" disabled={!of.canRedo} onclick={() => of.redo()}>
  Redo
</button>
