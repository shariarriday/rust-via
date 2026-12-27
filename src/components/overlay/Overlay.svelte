<script lang="ts">
  import { onMount } from 'svelte';
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import type { DefinitionRegistry } from '$lib/definition/registry';
  import type { Native } from '$lib/native';
  import { describeBinding } from '$lib/profiles/actions';
  import type { Binding, When } from '$lib/profiles/model';
  import { OverlayStore } from '$lib/state/overlay.svelte';

  // The page of the window that shows while the "Show my hotkeys" key is held.
  interface Props {
    native: Native;
    registry: DefinitionRegistry;
  }

  let { native, registry }: Props = $props();
  // svelte-ignore state_referenced_locally
  const store = new OverlayStore(native, registry);

  /** Short enough for a keycap. */
  const HOW: Readonly<Record<When, string>> = {
    press: '',
    tap: '',
    hold: 'Hold: ',
    double: '2×: ',
  };
  const describe = (binding: Binding) =>
    HOW[binding.when] + describeBinding(binding, store.references);

  onMount(() => {
    const refresh = () => void store.refresh();
    refresh();
    const following = native.onOverlayShown(refresh);
    return () => void following.then((stop) => stop());
  });
</script>

<main class="overlay">
  {#if store.loaded}
    <header>
      <h1>{store.profile || 'No profile'}</h1>
      {#if store.app}<span class="muted">for {store.app}</span>{/if}
    </header>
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
              main={alone.length ? alone.map(describe).join(' ') : legend}
              title={alone.map(describe).join(', ')}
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
          <li><kbd>{binding.trigger}</kbd> {describe(binding)}</li>
        {/each}
      </ul>
    {:else if !store.hotkeys.length}
      <p class="muted">No hotkeys here yet.</p>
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
