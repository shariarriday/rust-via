<script lang="ts">
  import VolumeField from './VolumeField.svelte';
  import { ACTIONS, choicesOf, firstValue, type References } from '$lib/profiles/actions';
  import type { Action, Binding } from '$lib/profiles/model';

  // What a hotkey does, and the value it does it with.
  interface Props {
    binding: Binding;
    /** What its value can refer to. */
    references: References;
  }

  let { binding = $bindable(), references }: Props = $props();
  const choices = $derived(choicesOf(binding.action, references));

  /** Values of one action mean nothing to another. */
  function setAction(action: Action) {
    binding.action = action;
    binding.value = firstValue(action, references);
  }
</script>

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

<style>
  .grow {
    flex: 1 1 7rem;
    min-width: 0;
  }
</style>
