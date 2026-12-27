<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../common/Icon.svelte';
  import PluginCard from './PluginCard.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    store: PluginsStore;
    toasts: ToastStore;
    demo: boolean;
  }

  let { store, toasts, demo }: Props = $props();
  onMount(() => {
    void store.loadDetails();
    return store.watch();
  });
</script>

<section class="card">
  <div class="card-head">
    <h2><Icon name="plugins" /> Plugins</h2>
    <p>
      Plugins light the bar and the keys, and keep going while this window is closed. When several
      are on, the first one in this list with something to show gets the lights: move your
      favourites up. While this window is in front, the keys show your own lighting, so you can edit
      it, unless you let a plugin show for 5 seconds.
    </p>
  </div>
  {#if demo}
    <p class="muted">The demo makes everything up. The desktop app uses your computer's own.</p>
  {:else if store.lights.strip === 'idle'}
    <p role="status">
      No keyboard is connected, so plugins have nothing to draw on. You can set them up all the
      same.
    </p>
  {:else if store.lights.off}
    <p role="status">The lights are off, so plugins have nothing to draw on.</p>
  {:else if store.lights.strip === 'unsupported'}
    <p role="status">
      This keyboard's firmware has no light bar the app can draw on. For the NUT65, build the
      firmware in <code>firmware/nut65</code>. Plugins that light the keys work without it.
    </p>
  {/if}
  {#if store.problem || store.lights.problem}
    <p class="error-text" role="alert">{store.problem || store.lights.problem}</p>
  {/if}
  {#if store.folder?.notice}
    <p class="error-text" role="alert">{store.folder.notice}</p>
  {/if}
</section>

<!-- A plugin that changed on disk begins anew. -->
{#each store.plugins as plugin, index (`${plugin.id} ${JSON.stringify(plugin.fields)}`)}
  <PluginCard
    {plugin}
    {store}
    {toasts}
    first={index === 0}
    last={index === store.plugins.length - 1}
  />
{/each}

{#if store.folder}
  <div class="folder">
    <p class="muted">
      To add a plugin of your own, put its folder in <code>{store.folder.path}</code>. It shows up
      here by itself.
    </p>
    {#each store.folder.problems as problem (problem)}
      <p class="error-text">Not used: {problem}</p>
    {/each}
  </div>
{/if}

<style>
  p {
    margin: 0;
  }

  .folder {
    margin-top: 1rem;
    font-size: 0.88rem;
  }

  code {
    overflow-wrap: anywhere;
  }
</style>
