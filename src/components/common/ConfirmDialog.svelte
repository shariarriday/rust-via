<script lang="ts">
  import type { ConfirmStore } from '$lib/state/confirm.svelte';

  interface Props {
    store: ConfirmStore;
  }

  let { store }: Props = $props();
  let dialog = $state<HTMLDialogElement>();

  $effect(() => {
    if (!dialog) return;
    if (store.current && !dialog.open) dialog.showModal();
    if (!store.current && dialog.open) dialog.close();
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="confirm-title"
  aria-describedby="confirm-message"
  oncancel={(event) => {
    event.preventDefault();
    store.answer(false);
  }}
>
  {#if store.current}
    <h2 id="confirm-title">{store.current.title}</h2>
    <p id="confirm-message" class="muted">{store.current.message}</p>
    <div class="buttons">
      <button class="btn" onclick={() => store.answer(false)}>Cancel</button>
      <button
        class="btn"
        class:btn-danger={store.current.danger}
        class:btn-primary={!store.current.danger}
        onclick={() => store.answer(true)}
      >
        {store.current.confirmLabel ?? 'Confirm'}
      </button>
    </div>
  {/if}
</dialog>

<style>
  dialog {
    max-width: min(440px, calc(100vw - 2rem));
    padding: 1.4rem 1.5rem 1.2rem;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.5);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: 0.5rem;
    margin-top: 1.2rem;
  }
</style>
