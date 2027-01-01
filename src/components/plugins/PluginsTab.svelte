<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../common/Icon.svelte';
  import PluginCard from './PluginCard.svelte';
  import type { Surroundings } from './editors';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props extends Surroundings {
    store: PluginsStore;
    toasts: ToastStore;
    demo: boolean;
  }

  let { store, toasts, demo, profiles = null, musicKeys }: Props = $props();
  const on = $derived(store.plugins.filter(({ enabled }) => enabled).length);
  onMount(() => {
    void store.loadDetails();
    return store.watch();
  });
</script>

<section class="card">
  <div class="card-head">
    <h2><Icon name="plugins" /> Live lights</h2>
    <p>
      Lights that show something, such as music, usage limits or a timer, also while this window is
      closed.
    </p>
    {#if on > 1}
      <p>
        The first one in this list with something to show gets the lights: move your favourites up.
      </p>
    {/if}
    {#if on}
      <p>
        While this window is in front, the keys show your own lighting, so you can edit it. “Show
        for 5 seconds” makes an exception.
      </p>
    {/if}
  </div>
  {#if demo}
    <p class="muted">The demo makes everything up. The desktop app uses your computer's own.</p>
  {:else if store.lights.strip === 'idle'}
    <p role="status">
      No keyboard is connected, so there are no lights to show anything on. You can set everything
      up all the same.
    </p>
  {:else if store.lights.off}
    <p role="status">The lights are off, so nothing shows.</p>
  {:else if profiles?.status?.paused}
    <p role="status">
      Everything is paused, so nothing shows. Untick <em>Pause</em> in the Profiles tab to go on.
    </p>
  {:else if store.lights.strip === 'unsupported'}
    <p role="status">
      This keyboard's firmware has no light bar the app can draw on, so only the keys can show
      something. For the bar of the NUT65, build the firmware in <code>firmware/nut65</code>.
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
{#each store.plugins as plugin (`${plugin.id} ${JSON.stringify(plugin.fields)}`)}
  <PluginCard {plugin} {store} {toasts} {profiles} {musicKeys} />
{/each}

{#if store.folder}
  <div class="folder">
    <p class="muted">
      To add a live light of your own, a plugin, put its folder in
      <code>{store.folder.path}</code>. It shows up here by itself.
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
