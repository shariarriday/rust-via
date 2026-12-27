<script lang="ts">
  import {
    ACTIONS,
    triggerFromEvent,
    type Action,
    type Binding,
    type Macro,
  } from '$lib/profiles/model';
  import type { PluginStatus } from '$lib/plugins/model';

  interface Props {
    binding: Binding;
    /** Tells hotkeys apart for screen readers, such as `1`. */
    name: string;
    macros: readonly Macro[];
    plugins: readonly PluginStatus[];
    onremove: () => void;
  }

  let { binding = $bindable(), name, macros, plugins, onremove }: Props = $props();
  let recording = $state(false);
  let trigger = $state<HTMLInputElement>();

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
    binding.value = action === 'toggle' ? 'rgb' : action === 'play' ? (macros[0]?.name ?? '') : '';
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
  <select
    aria-label="Action"
    value={binding.action}
    onchange={(event) => setAction(event.currentTarget.value as Action)}
  >
    {#each ACTIONS as action (action.value)}
      <option value={action.value}>{action.label}</option>
    {/each}
  </select>
  {#if binding.action === 'play'}
    <select class="grow" aria-label="Action value" bind:value={binding.value}>
      {#each macros as macro (macro)}<option value={macro.name}>{macro.name}</option>{/each}
      {#if !macros.some((macro) => macro.name === binding.value)}
        <option value={binding.value}>
          {binding.value ? `${binding.value} (missing)` : 'No saved macros yet'}
        </option>
      {/if}
    </select>
  {:else if binding.action === 'toggle'}
    <select class="grow" aria-label="Action value" bind:value={binding.value}>
      <option value="rgb">All lights</option>
      {#each plugins as plugin (plugin.id)}
        <option value="plugin:{plugin.id}">{plugin.name}</option>
      {/each}
      {#if binding.value !== 'rgb' && !plugins.some(({ id }) => binding.value === `plugin:${id}`)}
        <option value={binding.value}>{binding.value} (missing)</option>
      {/if}
    </select>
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
