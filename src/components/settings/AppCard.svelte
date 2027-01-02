<script lang="ts">
  import LabelsToggle from '../common/LabelsToggle.svelte';
  import Toggle from '../common/Toggle.svelte';
  import type { Task } from './task.svelte';
  import type { AppStore } from '$lib/state/app.svelte';

  interface Props {
    app: AppStore;
    task: Task;
  }

  let { app, task }: Props = $props();
</script>

<section class="card" aria-label="App">
  <div class="card-head">
    <h2>App</h2>
    <span class="muted">Version {app.version}</span>
    <p>
      Closing the window leaves the app running, so that hotkeys, profiles and lights go on working.
      <em>Quit</em> ends it, and the keyboard goes back to its own lighting.
    </p>
  </div>
  <Toggle label="Start at login" on={app.startsAtLogin} onturn={app.startAtLogin} />
  <div class="option"><LabelsToggle {app} /></div>
  <div class="option">
    {#if app.legends.layout}
      <Toggle
        label="Draw the keys with your computer's layout"
        on={!app.legends.us}
        onturn={app.legends.useLayout}
      />
      <p class="muted">
        Such as Ö where a US keyboard has a semicolon. Only what is drawn changes: keycodes, hotkeys
        and files keep their US names, and a key's details tell which one it is there.
      </p>
    {:else}
      <p class="muted">
        Keys are drawn as on a US keyboard, because this desktop does not tell which layout is in
        use.
      </p>
    {/if}
  </div>
  <p class="option muted">
    Everything in this window is drawn at {app.size}%. Ctrl with plus or minus changes that, and
    Ctrl with 0 puts it back to 100%.
  </p>
  <button class="btn quit" disabled={task.busy} onclick={() => app.quit()}>Quit</button>
</section>

<style>
  .quit {
    margin-top: 0.9rem;
  }

  .option {
    margin-top: 0.6rem;
  }

  .option p {
    margin: 0.2rem 0 0;
    font-size: 0.85rem;
  }

  p.option {
    margin-bottom: 0;
    font-size: 0.85rem;
  }
</style>
