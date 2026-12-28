<script lang="ts">
  import CopyButton from '../common/CopyButton.svelte';
  import Toggle from '../common/Toggle.svelte';
  import type { Task } from './task.svelte';
  import type { AppStore } from '$lib/state/app.svelte';

  interface Props {
    app: AppStore;
    task: Task;
  }

  let { app, task }: Props = $props();
  let report = $state('');

  const write = () =>
    task.run('Writing the report', async () => {
      report = await app.problemReport();
    });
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
  <div class="legends">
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
  <div class="row">
    <button class="btn" disabled={task.busy} onclick={write}>Copy a problem report…</button>
    <button class="btn" disabled={task.busy} onclick={() => app.quit()}>Quit</button>
  </div>
  {#if report}
    <p class="muted">
      This is all it says. What you typed or named, such as apps, commands and texts, is left out.
      Read it before you pass it on: the app only puts it on the clipboard, and sends it nowhere.
    </p>
    <textarea readonly aria-label="Problem report" rows={report.split('\n').length + 1}
      >{report}</textarea
    >
    <CopyButton text={report} label="Copy" />
  {/if}
</section>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
    margin-top: 0.9rem;
  }

  .legends {
    margin-top: 0.6rem;
  }

  .legends p {
    margin: 0.2rem 0 0;
    font-size: 0.85rem;
  }

  p {
    margin: 0.9rem 0 0.6rem;
  }

  textarea {
    display: block;
    width: 100%;
    margin-bottom: 0.6rem;
    font-family: var(--mono);
    font-size: 0.8rem;
  }
</style>
