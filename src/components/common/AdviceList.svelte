<script lang="ts" generics="T extends { readonly text: string }">
  interface Props {
    items: readonly T[];
    summary: string;
    /** Names the list for screen readers. */
    label: string;
    /** Shows what a piece of advice is about. */
    onshow: (item: T) => void;
  }

  let { items, summary, label, onshow }: Props = $props();
</script>

{#if items.length}
  <details class="muted">
    <summary>{summary}</summary>
    <ul aria-label={label}>
      {#each items as item, index (index)}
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
