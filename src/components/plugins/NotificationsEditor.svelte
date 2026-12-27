<script lang="ts">
  import ColorList from './ColorList.svelte';
  import type { EditorProps } from './editors';
  import RangeField from '../common/RangeField.svelte';
  import {
    describeWaiting,
    type NotificationReadings,
    type NotificationSettings,
  } from '$lib/plugins/notifications';
  import { appId } from '$lib/profiles/model';

  let { draft, plugin }: EditorProps = $props();
  const settings = $derived(draft.settings as NotificationSettings);
  const readings = $derived(plugin.readings as NotificationReadings);
  const isListed = (app: string) => settings.apps.some((known) => appId(known.app) === appId(app));
  const suggestions = $derived(readings.recent.filter((app) => !isListed(app)));
  let name = $state('');

  function add(app: string) {
    if (app.trim() && !isListed(app)) settings.apps.push({ app: app.trim(), color: '#ff0080' });
    name = '';
  }
</script>

<p role="status">{describeWaiting(readings)}</p>
<ColorList bind:items={settings.apps} label="Colours of programs" nameOf={({ app }) => app} />
<form
  onsubmit={(event) => {
    event.preventDefault();
    add(name);
  }}
>
  <input
    type="text"
    aria-label="Program to add"
    placeholder="Program, e.g. Discord.exe"
    bind:value={name}
  />
  <button class="btn btn-sm" type="submit" disabled={!name.trim()}>Give it a colour</button>
  {#each suggestions as app (app)}
    <button type="button" class="chip" title="Give {app} a colour" onclick={() => add(app)}>
      + {app}
    </button>
  {/each}
</form>
<div class="fields">
  <label class="check">
    <input type="checkbox" bind:checked={settings.others} /> Show every other program too
  </label>
  {#if settings.others}
    <label class="check">
      <input type="color" bind:value={settings.color} /> Colour of the others
    </label>
  {/if}
  <RangeField label="Flashes" min={1} max={20} bind:value={settings.flashes} />
  <label class="check">
    <input type="checkbox" bind:checked={settings.stay} /> Stay lit until I look at the program
  </label>
  <label class="check">
    <input type="checkbox" bind:checked={settings.keys} /> Light the keys too
  </label>
</div>
<p class="muted">Only which program it is gets looked at, never what a notification says.</p>

<style>
  p {
    margin: 0;
    font-size: 0.88rem;
  }

  [role='status'] {
    font-weight: 600;
  }

  form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
  }
</style>
