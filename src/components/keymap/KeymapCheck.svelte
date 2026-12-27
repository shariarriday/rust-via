<script lang="ts">
  import type { Advice } from '$lib/keycodes/check';

  interface Props {
    advice: readonly Advice[];
    /** Shows what a piece of advice is about. */
    onshow: (advice: Advice) => void;
  }

  let { advice, onshow }: Props = $props();
</script>

{#if advice.length}
  <details class="muted">
    <summary>
      {advice.length === 1 ? 'One thing' : `${advice.length} things`} in this keymap may be a mistake
    </summary>
    <ul aria-label="Possible mistakes">
      {#each advice as item, index (index)}
        <li>
          <button class="btn btn-ghost btn-sm" onclick={() => onshow(item)}>{item.text}</button>
        </li>
      {/each}
    </ul>
  </details>
{/if}

<style>
  details {
    margin-bottom: 1rem;
    font-size: 0.9rem;
  }

  summary {
    cursor: pointer;
  }

  ul {
    max-height: 14rem;
    margin: 0.3rem 0 0;
    padding: 0;
    list-style: none;
    overflow-y: auto;
  }

  button {
    text-align: left;
  }
</style>
