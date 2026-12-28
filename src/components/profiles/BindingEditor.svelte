<script lang="ts">
  import ActionFields from './ActionFields.svelte';
  import { WHENS, type References } from '$lib/profiles/actions';
  import type { Binding } from '$lib/profiles/model';
  import { KeyRecorder } from '$lib/state/key-recorder.svelte';

  interface Props {
    binding: Binding;
    /** Tells hotkeys apart for screen readers, such as `1`. */
    name: string;
    /** What its value can refer to. */
    references: References;
    onremove: () => void;
  }

  let { binding = $bindable(), name, references, onremove }: Props = $props();
  let trigger = $state<HTMLInputElement>();
  // Esc and Tab are typed to use them.
  const recorder = new KeyRecorder((keys) => (binding.trigger = keys));

  function startRecording() {
    recorder.start();
    trigger?.focus();
  }
</script>

<div class="binding" class:off={!binding.enabled}>
  <input type="checkbox" aria-label="Use hotkey {name}" bind:checked={binding.enabled} />
  <input
    type="text"
    class="trigger"
    class:recording={recorder.recording}
    aria-label="Key or shortcut"
    placeholder={recorder.recording ? 'Press keys…' : 'e.g. Ctrl+Shift+F1'}
    bind:this={trigger}
    bind:value={binding.trigger}
    onkeydown={recorder.onkeydown}
    onkeyup={recorder.onkeyup}
    onblur={recorder.stop}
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

  .off > :global(:not([type='checkbox'], :focus-within)) {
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
