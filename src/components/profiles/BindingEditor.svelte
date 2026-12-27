<script lang="ts">
  import ActionFields from './ActionFields.svelte';
  import { WHENS, type References } from '$lib/profiles/actions';
  import { keyFromEvent, triggerFromEvent, type Binding } from '$lib/profiles/model';

  interface Props {
    binding: Binding;
    /** Tells hotkeys apart for screen readers, such as `1`. */
    name: string;
    /** What its value can refer to. */
    references: References;
    onremove: () => void;
  }

  let { binding = $bindable(), name, references, onremove }: Props = $props();
  let recording = $state(false);
  let trigger = $state<HTMLInputElement>();
  /** The key that is down while recording: with the next one it makes a pair, such as `CAPS+T`. */
  let held: { code: string; name: string } | null = null;

  function startRecording() {
    recording = true;
    held = null;
    trigger?.focus();
  }

  function record(event: KeyboardEvent) {
    if (!recording) return;
    // Esc cancels and Tab moves on, as everywhere else; type "ESC" or "TAB" to use them.
    if (!held && (event.key === 'Escape' || event.key === 'Tab')) {
      recording = false;
      return;
    }
    event.preventDefault();
    const name = keyFromEvent(event);
    if (!name || event.code === held?.code) return;
    binding.trigger = triggerFromEvent(event, held?.name) ?? '';
    if (held) recording = false;
    else held = { code: event.code, name };
  }

  /** Without another key it was all. */
  function letGo(event: KeyboardEvent) {
    if (event.code === held?.code) recording = false;
  }
</script>

<div class="binding" class:off={!binding.enabled}>
  <input type="checkbox" aria-label="Use hotkey {name}" bind:checked={binding.enabled} />
  <input
    type="text"
    class="trigger"
    class:recording
    aria-label="Key or shortcut"
    placeholder={recording ? 'Press keys…' : 'e.g. Ctrl+Shift+F1'}
    bind:this={trigger}
    bind:value={binding.trigger}
    onkeydown={record}
    onkeyup={letGo}
    onblur={() => (recording = false)}
  />
  <button class="btn btn-sm" aria-label="Record key {name}" onclick={startRecording}>Record</button>
  <select aria-label="How it is pressed" bind:value={binding.when}>
    {#each WHENS as when (when.value)}<option value={when.value}>{when.label}</option>{/each}
  </select>
  <ActionFields bind:action={binding.action} bind:value={binding.value} {references} />
  <button class="btn btn-ghost btn-sm" aria-label="Remove key {binding.trigger}" onclick={onremove}>
    Remove
  </button>
</div>

<style>
  .binding {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    margin-top: 0.5rem;
  }

  .off > :global(:not([type='checkbox'])) {
    opacity: 0.6;
  }

  .trigger {
    width: 9rem;
  }

  .recording {
    border-color: var(--accent);
    box-shadow: var(--focus-ring);
  }
</style>
