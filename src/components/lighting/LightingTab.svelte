<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../common/Icon.svelte';
  import LightBarCard from './LightBarCard.svelte';
  import LightingPreview from './LightingPreview.svelte';
  import MenuItems from './MenuItems.svelte';
  import QuietCard from './QuietCard.svelte';
  import ScenesCard from './ScenesCard.svelte';
  import { menuLookup } from '$lib/definition/menu-values';
  import { collectControls, isNodeVisible } from '$lib/definition/menus';
  import { describeLighting, findLightingControls } from '$lib/lighting/preview';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    controller: KeyboardController;
    plugins: PluginsStore;
    /** Only the desktop app has them. */
    profiles?: ProfilesStore | null;
    toasts: ToastStore;
    /** Shows the Live lights tab. */
    onlivelights?: () => void;
  }

  let { controller, plugins, profiles = null, toasts, onlivelights }: Props = $props();
  onMount(() => plugins.watch());

  const pages = $derived(controller.definition?.menus ?? []);
  const controls = $derived(collectControls(pages));
  const lookup = $derived(menuLookup(controls, controller.menuValues));
  const { lightBar } = $derived(controller.model);
  const lightingControls = $derived(findLightingControls(controls));
  const lighting = $derived(
    describeLighting(lightingControls, controller.menuValues, controller.model),
  );
  const matrix = $derived(
    controls.find(
      (c) =>
        c.id === 'id_qmk_rgb_matrix_effect' &&
        c.command.length === 2 &&
        c.command[0] === 3 &&
        c.command[1] === 2 &&
        c.type === 'dropdown',
    ),
  );
  const effect = $derived(matrix ? controller.menuValues[matrix.id]?.[0] : undefined);
  const shared = $derived(lightBar?.sharedEffects.includes(effect ?? -1) ?? false);
</script>

{#if lighting}
  <LightingPreview {controller} {lighting} {plugins} {shared} />
{/if}

{#if plugins.lights.off}
  <p class="card" role="status">The lights are off. Turn them back on to change how they look.</p>
{/if}

<!-- Nobody would see an edit while every light is off. -->
<fieldset class="columns" class:single={!lightBar} disabled={plugins.lights.off}>
  <div class="pages">
    {#each pages as page, index (index)}
      {#if isNodeVisible(page, lookup)}
        <section class="card" aria-label={page.label || 'Settings'}>
          {#if page.label}
            <div class="card-head">
              <h2><Icon name="lighting" /> {page.label}</h2>
            </div>
          {/if}
          <MenuItems nodes={page.items} {lookup} {controller} />
        </section>
      {/if}
    {:else}
      <p class="muted">This keyboard's definition has no lighting or custom settings.</p>
    {/each}
    <p class="muted note">
      Changes apply instantly and are saved to the keyboard automatically a moment after you stop
      adjusting.
    </p>
  </div>

  {#if lightBar}
    <LightBarCard info={lightBar} {controller} {matrix} {effect} {shared} {onlivelights} />
  {/if}
</fieldset>

{#if profiles?.loaded}
  <ScenesCard
    {controller}
    controls={lightingControls}
    store={profiles}
    {toasts}
    disabled={plugins.lights.off}
  />
{/if}
<QuietCard {plugins} />

<style>
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1.7fr) minmax(280px, 1fr);
    align-items: start;
    gap: 1rem;
    min-width: 0;
    margin: 1rem 0 0;
    padding: 0;
    border: none;
  }

  .columns.single {
    grid-template-columns: minmax(0, 1fr);
  }

  .pages {
    min-width: 0;
  }

  .note {
    font-size: 0.85rem;
    margin: 0.75rem 0 0;
  }

  @media (max-width: 900px) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
