<script lang="ts">
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    store: ToastStore;
  }

  let { store }: Props = $props();
</script>

<div class="toasts" aria-live="polite" aria-relevant="additions">
  {#each store.items as toast (toast.id)}
    <div class="toast {toast.kind}" role={toast.kind === 'error' ? 'alert' : 'status'}>
      <span>{toast.message}</span>
      <button class="close" aria-label="Dismiss" onclick={() => store.dismiss(toast.id)}>×</button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 1rem;
    bottom: 1rem;
    z-index: 50;
    display: grid;
    gap: 0.5rem;
    width: min(380px, calc(100vw - 2rem));
  }

  .toast {
    display: flex;
    align-items: flex-start;
    gap: 0.75rem;
    padding: 0.7rem 0.8rem 0.7rem 1rem;
    border: 1px solid var(--border);
    border-left: 4px solid var(--accent);
    border-radius: var(--radius-sm);
    background: var(--surface);
    box-shadow: var(--shadow);
    font-size: 0.92rem;
  }

  .toast span {
    flex: 1;
  }

  .success {
    border-left-color: var(--success);
  }

  .error {
    border-left-color: var(--danger);
  }

  .close {
    border: none;
    background: none;
    color: var(--muted);
    font-size: 1.2rem;
    line-height: 1;
    cursor: pointer;
  }
</style>
