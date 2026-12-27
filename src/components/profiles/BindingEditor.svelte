<script lang="ts">
  import VolumeField from './VolumeField.svelte';
  import { ACTIONS, choicesOf, firstValue, WHENS, type References } from '$lib/profiles/actions';
  import { triggerFromEvent, type Action, type Binding } from '$lib/profiles/model';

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
  const choices = $derived(choicesOf(binding.action, references));

  function startRecording() {
    recording = true;
    trigger?.focus();
  }

  function record(event: KeyboardEvent) {
    if (!recording) return;
    // Esc cancels and Tab moves on, as everywhere else; type "ESC" or "TAB" to use them.
    if (event.key === 'Escape' || event.key === 'Tab') {
      recording = false;
      return;
    }
    event.preventDefault();
    const keys = triggerFromEvent(event);
    if (!keys) return;
    binding.trigger = keys;
    recording = false;
  }

  /** Values of one action mean nothing to another. */
  function setAction(action: Action) {
    binding.action = action;
    binding.value = firstValue(action, references);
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
    onblur={() => (recording = false)}
  />
  <button class="btn btn-sm" aria-label="Record key {name}" onclick={startRecording}>Record</button>
  <select aria-label="How it is pressed" bind:value={binding.when}>
    {#each WHENS as when (when.value)}<option value={when.value}>{when.label}</option>{/each}
  </select>
  <select
    aria-label="Action"
    value={binding.action}
    onchange={(event) => setAction(event.currentTarget.value as Action)}
  >
    {#each ACTIONS as action (action.value)}
      <option value={action.value}>{action.label}</option>
    {/each}
  </select>
  {#if choices}
    <select class="grow" aria-label="Action value" bind:value={binding.value}>
      {#each choices as choice, index (index)}
        <option value={choice.value}>{choice.label}</option>
      {/each}
      {#if !choices.some(({ value }) => value === binding.value)}
        <option value={binding.value}>
          {binding.value ? `${binding.value} (missing)` : 'Nothing to choose yet'}
        </option>
      {/if}
    </select>
  {:else if binding.action === 'volume'}
    <VolumeField bind:value={binding.value} />
  {:else if binding.action === 'overlay'}
    <span class="grow muted">On screen, for as long as the key is held.</span>
  {:else}
    <input
      type="text"
      class="grow"
      aria-label="Action value"
      placeholder={ACTIONS.find((action) => action.value === binding.action)?.placeholder}
      bind:value={binding.value}
    />
  {/if}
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

  .off > :not([type='checkbox']) {
    opacity: 0.6;
  }

  .trigger {
    width: 9rem;
  }

  .grow {
    flex: 1 1 7rem;
    min-width: 0;
  }

  .recording {
    border-color: var(--accent);
    box-shadow: var(--focus-ring);
  }
</style>
