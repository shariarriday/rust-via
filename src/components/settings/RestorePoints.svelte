<script lang="ts">
  import { onMount } from 'svelte';
  import { askAndRestore, type RestoreContext } from './restore';
  import type { Task } from './task.svelte';
  import { CAUSES, madeAt, type RestorePoint } from '$lib/backup/history';
  import type { RestorePointsStore } from '$lib/state/restore-points.svelte';

  interface Props {
    store: RestorePointsStore;
    context: RestoreContext;
    task: Task;
    /** Every light is off, and lighting cannot be restored now. */
    locked: boolean;
  }

  let { store, context, task, locked }: Props = $props();
  onMount(() => void store.refresh());

  const restore = (point: RestorePoint) =>
    task.run('Restore', async () =>
      askAndRestore(await store.read(point), `the copy of ${madeAt(point)}`, context, point.id),
    );
</script>

<section aria-label="Restore points">
  <h3>Restore points</h3>
  <p class="muted">
    Copies of your setup, to go back to after a mistake. One is kept before every reset and restore,
    and once a day when something changed. The last 20 stay on this computer, with your text
    shortcuts in them.
  </p>
  {#if store.problem}<p class="error-text" role="alert">{store.problem}</p>{/if}
  {#if locked && store.points.length}
    <p role="status">The lights are off. Turn them back on to go back to a copy.</p>
  {/if}
  <ul>
    {#each store.points as point (point.id)}
      <li>
        <span class="what">
          <strong>{madeAt(point)}</strong>
          <span class="muted">
            {CAUSES[point.cause]} · {point.keyboard ?? 'This computer only, without a keyboard'}
          </span>
        </span>
        <button
          class="btn btn-sm"
          aria-label="Restore the copy of {madeAt(point)}: {CAUSES[point.cause]}"
          disabled={task.busy || locked}
          onclick={() => restore(point)}
        >
          Restore…
        </button>
      </li>
    {:else}
      <li class="muted">None yet.</li>
    {/each}
  </ul>
</section>

<style>
  section {
    margin-top: 1.4rem;
  }

  h3 {
    margin: 0 0 0.3rem;
  }

  ul {
    display: grid;
    gap: 0.4rem;
    max-height: 11rem;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.45rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }

  .what {
    display: flex;
    flex-wrap: wrap;
    gap: 0 0.7rem;
  }
</style>
