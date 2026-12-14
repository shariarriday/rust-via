<script lang="ts">
  import MenuItems from './MenuItems.svelte';
  import MenuControlView from './MenuControl.svelte';
  import { isNodeVisible, type MenuNode } from '$lib/definition/menus';
  import type { ValueLookup } from '$lib/definition/show-if';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';

  interface Props {
    nodes: readonly MenuNode[];
    lookup: ValueLookup;
    controller: KeyboardController;
  }

  let { nodes, lookup, controller }: Props = $props();
</script>

<div class="items">
  {#each nodes as node, index (node.kind === 'control' ? node.id : `group-${index}`)}
    {#if isNodeVisible(node, lookup)}
      {#if node.kind === 'group'}
        <div class="group">
          {#if node.label}<h3>{node.label}</h3>{/if}
          <MenuItems nodes={node.items} {lookup} {controller} />
        </div>
      {:else}
        <MenuControlView
          control={node}
          value={controller.menuValues[node.id]}
          unsupported={controller.unsupportedMenuIds.includes(node.id)}
          codec={controller.codec}
          onchange={(bytes) => controller.setMenuValue(node, bytes)}
        />
      {/if}
    {/if}
  {/each}
</div>

<style>
  .items {
    display: grid;
    gap: 0.9rem;
  }

  .group {
    padding-top: 0.25rem;
  }

  .group h3 {
    color: var(--muted);
    font-size: 0.8rem;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    margin-bottom: 0.75rem;
  }
</style>
