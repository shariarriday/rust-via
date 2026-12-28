<script lang="ts">
  import { resolveLayout } from '$lib/definition/layout';
  import type { LightBarModel } from '$lib/device/model';
  import { barActions } from '$lib/device/light-bar';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';

  let { controller, info }: { controller: KeyboardController; info: LightBarModel } = $props();
  let layer = $state(1);
  let target = $state(-1);
  let action = $state(0);
  let busy = $state(false);

  const active = $derived(controller.keymap[layer] ? layer : 0);
  const codec = $derived(controller.codec!);
  const keys = $derived(
    resolveLayout(controller.definition?.keys ?? [], controller.layoutOptions).keys.map((key) => {
      const base = controller.keymap[0]?.[key.row]?.[key.col] ?? 0;
      return {
        ...key,
        label: codec.shown(base)?.title ?? codec.describe(base).main,
        code: controller.keymap[active]?.[key.row]?.[key.col] ?? 0,
      };
    }),
  );
  const actions = $derived(
    barActions(info, controller.definition?.customKeycodes ?? [], codec, controller.keymap),
  );
  const selected = $derived(keys.find((k) => k.index === target));
  const assignment = $derived(actions[action]);

  async function assign() {
    if (!selected || !assignment || busy) return;
    busy = true;
    try {
      await controller.setKeycode(active, selected.row, selected.col, assignment.code);
    } finally {
      busy = false;
    }
  }
</script>

{#if actions.length}
  <div class="shortcuts">
    <label>
      Shortcuts
      <select
        aria-label="Shortcut layer"
        value={active}
        onchange={(e) => {
          layer = Number(e.currentTarget.value);
          target = -1;
        }}
      >
        {#each controller.keymap as _, index (index)}
          <option value={index}>Layer {index}</option>
        {/each}
      </select>
    </label>

    <p class="muted">
      Press the assigned key on this layer. On the stock layout, hold Fn for layer 1.
    </p>
    {#each actions as item (item.code)}
      <div class="row">
        <span>{item.action}</span>
        <span class="bindings">
          {#each keys.filter((k) => k.code === item.code) as key (key.index)}
            <kbd class="key">{key.label || `[${key.row},${key.col}]`}</kbd>
          {:else}
            <span class="muted">Unassigned</span>
          {/each}
        </span>
      </div>
    {/each}

    <details>
      <summary>Assign a shortcut</summary>
      <select aria-label="Light bar action" bind:value={action}>
        {#each actions as item, index (item.code)}
          <option value={index}>{item.name}</option>
        {/each}
      </select>
      <select aria-label="Shortcut key" bind:value={target}>
        <option value={-1}>Choose a key…</option>
        {#each keys as key (key.index)}
          <option value={key.index}>{key.label} · {key.row},{key.col}</option>
        {/each}
      </select>
      {#if selected}
        <p class="muted">Replaces {codec.format(selected.code)} on layer {active}.</p>
      {/if}
      <button
        class="btn btn-primary"
        disabled={busy || !selected || !assignment || selected.code === assignment.code}
        onclick={assign}
      >
        Assign key
      </button>
    </details>
  </div>
{/if}

<style>
  .shortcuts {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.7rem;
    border-top: 1px solid var(--border);
    padding-top: 1rem;
    font-size: 0.9rem;
  }

  label,
  .row {
    display: flex;
    justify-content: space-between;
    gap: 0.5rem;
    align-items: center;
    flex-wrap: wrap;
  }

  label,
  summary {
    font-weight: 600;
  }

  .bindings {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }

  summary {
    cursor: pointer;
  }

  p {
    font-size: 0.85rem;
    margin: 0;
  }

  details > :not(summary) {
    width: 100%;
    margin-top: 0.6rem;
  }
</style>
