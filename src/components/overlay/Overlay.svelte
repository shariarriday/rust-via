<script lang="ts">
  import { onMount } from 'svelte';
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import LayerView from './LayerView.svelte';
  import type { DefinitionRegistry } from '$lib/definition/registry';
  import type { Native } from '$lib/native';
  import { describeHotkeys } from '$lib/profiles/hotkeys';
  import type { Binding } from '$lib/profiles/model';
  import { OverlayStore } from '$lib/state/overlay.svelte';

  // The page of the window that shows while the "Show my hotkeys" key, or the key of a
  // layer, is held, and for a moment what a hotkey did.
  interface Props {
    native: Native;
    registry: DefinitionRegistry;
  }

  let { native, registry }: Props = $props();
  // svelte-ignore state_referenced_locally
  const store = new OverlayStore(native, registry);

  const describe = (bindings: readonly Binding[], between?: string) =>
    describeHotkeys(bindings, store.references, between);
  const title = $derived.by(() => {
    const layer = store.layer?.layer;
    if (layer === undefined) return store.profile || 'No profile';
    return store.board?.model.layerTitle(layer) ?? `Layer ${layer}`;
  });

  onMount(() => {
    let told = false;
    const following = native.onOverlayShown((view) => {
      told = true;
      void store.refresh(view);
    });
    // The first time, the window appeared before this page could listen.
    void native.overlayView().then((view) => {
      if (!told) void store.refresh(view);
    });
    return () => void following.then((stop) => stop());
  });
</script>

<main class="overlay">
  {#if store.view?.show === 'label'}
    <p class="label" class:failed={store.view.failed} role="status">{store.view.text}</p>
  {:else if store.view && store.loaded}
    <header>
      <h1>{title}</h1>
      {#if store.app && !store.layer}<span class="muted">for {store.app}</span>{/if}
      {#if store.layer && !store.board}
        <span class="muted">The keyboard did not tell what its keys do.</span>
      {/if}
    </header>
    {#if store.layer}
      {#if store.board}<LayerView {store} board={store.board} {title} />{/if}
    {:else}
      {#if store.board}
        {@const { layout, codec, keys } = store.board}
        <KeyboardView {layout} label="Hotkeys">
          {#snippet key(k, box)}
            {@const code = keys[k.row]?.[k.col] ?? 0}
            {@const { alone, shared } = store.on(code)}
            {@const legend = codec.describe(code).main}
            <div class:unused={!alone.length && !shared}>
              <KeyCap
                {box}
                top={alone.length === 1 ? legend : ''}
                main={alone.length ? describe(alone) : legend}
                title={describe(alone, ', ')}
                selected={alone.length > 0}
                tint={shared ? 'color-mix(in srgb, var(--accent) 30%, var(--key-face))' : null}
              />
            </div>
          {/snippet}
        </KeyboardView>
      {/if}
      {#if store.listed.length}
        <ul aria-label="Shortcuts">
          {#each store.listed as binding, index (index)}
            <li><kbd>{binding.trigger}</kbd> {describe([binding])}</li>
          {/each}
          {#if store.board?.codec.isForeign}
            <li class="muted">Keys are named as on a US keyboard.</li>
          {/if}
        </ul>
      {:else if !store.hotkeys.length}
        <p class="muted">No hotkeys here yet.</p>
      {/if}
    {/if}
  {/if}
</main>

<style>
  .overlay {
    display: flex;
    flex-direction: column;
    justify-content: end;
    gap: 0.6rem;
    height: 100vh;
    padding: 0.8rem;
    overflow: hidden;
  }

  /* Its shadow would end at the edges of the window. */
  .overlay :global(.case) {
    box-shadow: inset 0 0 0 1px var(--case-edge);
  }

  header,
  ul {
    margin: 0 auto;
    padding: 0.4rem 1rem;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: color-mix(in srgb, var(--surface) 94%, transparent);
  }

  .label {
    align-self: center;
    max-width: 40rem;
    padding: 0.5rem 1.2rem;
    border: 1px solid var(--border);
    border-radius: 14px;
    background: color-mix(in srgb, var(--surface) 94%, transparent);
    font-size: 1.05rem;
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .label.failed {
    border-color: var(--danger);
    font-size: 0.95rem;
    font-weight: 400;
  }

  header {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
  }

  h1 {
    margin: 0;
    font-size: 1rem;
  }

  p {
    margin: 0;
    text-align: center;
  }

  ul {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 0.3rem 1.2rem;
    max-width: 100%;
    list-style: none;
    font-size: 0.88rem;
  }

  li {
    max-width: 24rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  kbd {
    padding: 0.05rem 0.4rem;
    border-radius: 6px;
    background: var(--accent-soft);
    font: inherit;
    font-weight: 700;
  }

  .unused {
    opacity: 0.45;
  }
</style>
