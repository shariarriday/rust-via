<script lang="ts">
  import Toggle from './common/Toggle.svelte';
  import type { AppStore } from '$lib/state/app.svelte';

  interface Props {
    app: AppStore;
  }

  let { app }: Props = $props();
</script>

<!-- Shown once: nothing else tells that closing the window does not quit. -->
<section class="card" aria-label="How the app starts and quits">
  <h2>Closing this window does not quit the app</h2>
  <p>
    rust-via keeps running in the background, so that your hotkeys, profiles and lights go on
    working. It also starts when you log in, as long as the switch below is on. To quit, choose
    <em>Quit</em> in Settings under <em>App</em>, or in the menu of its icon in the tray.
  </p>
  <div class="row">
    <Toggle label="Start at login" on={app.startsAtLogin} onturn={app.startAtLogin} />
    <button class="btn btn-primary" onclick={() => app.welcomed()}>Got it</button>
  </div>
</section>

<style>
  .card {
    margin-bottom: 1.4rem;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.6rem;
  }
</style>
