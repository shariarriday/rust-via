<script lang="ts" generics="T extends { color: string }">
  interface Props {
    items: T[];
    label: string;
    nameOf: (item: T) => string;
  }

  let { items = $bindable(), label, nameOf }: Props = $props();
</script>

{#if items.length}
  <ul aria-label={label}>
    {#each items as item, index (index)}
      <li>
        <input
          type="color"
          aria-label="Colour of {nameOf(item)}"
          bind:value={items[index]!.color}
        />
        <span>{nameOf(item)}</span>
        <button
          class="btn btn-ghost btn-sm"
          aria-label="Remove {nameOf(item)}"
          onclick={() => items.splice(index, 1)}
        >
          Remove
        </button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  ul {
    display: grid;
    gap: 0.3rem;
    max-width: 26rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 0.6rem;
  }

  span {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
