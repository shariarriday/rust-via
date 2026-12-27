<script lang="ts">
  import ActionFields from '../profiles/ActionFields.svelte';
  import { doText } from '$lib/macros/routine';
  import { firstValue, MACRO_ACTIONS, type References } from '$lib/profiles/actions';
  import type { Action } from '$lib/profiles/model';

  interface Props {
    /** The macro it is for. */
    name: string;
    references: References;
    /** Gets the action as macro text. */
    onadd: (text: string) => void;
  }

  let { name, references, onadd }: Props = $props();
  let action = $state<Action>('open');
  let value = $state('');
  let open = $state(false);

  function add() {
    onadd(doText(action, value));
    value = firstValue(action, references);
    open = false;
  }
</script>

<div class="add">
  <button
    class="btn btn-sm"
    aria-label="Add action to {name}"
    aria-expanded={open}
    onclick={() => (open = !open)}
  >
    {open ? 'Cancel' : 'Add action'}
  </button>
  {#if open}
    <ActionFields bind:action bind:value {references} actions={MACRO_ACTIONS} />
    <button class="btn btn-sm" disabled={!value.trim()} onclick={add}>Insert</button>
  {/if}
</div>

<style>
  .add {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
</style>
