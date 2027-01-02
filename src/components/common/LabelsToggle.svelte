<script lang="ts">
  import Toggle from './Toggle.svelte';
  import type { AppStore } from '$lib/state/app.svelte';

  // Both in the settings of the app and in those of hotkeys, as people look for it in either.
  interface Props {
    app: AppStore;
  }

  let { app }: Props = $props();
</script>

{#if app.labels}
  <Toggle label="Say on the screen what a hotkey did" on={app.labels.on} onturn={app.turnLabels} />
  <p class="muted">
    For a moment, where nothing else shows it: “Sound: Headset”, “Volume 40%”, or why it did not
    work.
    {#if app.labels.takesFocus}
      Your desktop may take the keys away from the app you are using meanwhile, so this is off
      unless you want it.
    {/if}
  </p>
{/if}

<style>
  p {
    margin: 0.2rem 0 0;
    font-size: 0.85rem;
  }
</style>
