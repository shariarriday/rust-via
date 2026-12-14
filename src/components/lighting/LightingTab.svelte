<script lang="ts">
  import Icon from '../common/Icon.svelte';
  import LightBarCard from './LightBarCard.svelte';
  import LightingPreview from './LightingPreview.svelte';
  import MenuItems from './MenuItems.svelte';
  import { menuLookup } from '$lib/definition/menu-values';
  import { collectControls, isNodeVisible } from '$lib/definition/menus';
  import { deviceExtras, type DeviceExtras } from '$lib/device/extras';
  import { describeLighting, findLightingControls } from '$lib/lighting/preview';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';

  interface Props {
    controller: KeyboardController;
  }

  let { controller }: Props = $props();

  const pages = $derived(controller.definition?.menus ?? []);
  const controls = $derived(collectControls(pages));
  const lookup = $derived(menuLookup(controls, controller.menuValues));
  const lighting = $derived(findLightingControls(controls));
  const preview = $derived(describeLighting(lighting, controller.menuValues));
  const extras: DeviceExtras = $derived(
    controller.definition
      ? deviceExtras(controller.definition.vendorId, controller.definition.productId)
      : {},
  );
</script>

{#if preview}
  <LightingPreview {controller} {preview} lightBar={!!extras.lightBar} />
{/if}

<div class="columns" class:single={!extras.lightBar}>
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

  {#if extras.lightBar}
    <LightBarCard info={extras.lightBar} />
  {/if}
</div>

<style>
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1.7fr) minmax(280px, 1fr);
    align-items: start;
    gap: 1rem;
    margin-top: 1rem;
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
