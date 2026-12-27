<script lang="ts">
  import ColorList from './ColorList.svelte';
  import type { EditorProps } from './editors';
  import type { LanguageReadings, LanguageSettings } from '$lib/plugins/language';

  /** Colours that are easy to tell apart, for the next language. */
  const COLORS = ['#00a0ff', '#ff8000', '#30ff60', '#ff30c0'];

  let { draft, plugin }: EditorProps = $props();
  const settings = $derived(draft.settings as LanguageSettings);
  const now = $derived((plugin.readings as LanguageReadings).now);
  const listed = $derived(settings.languages.some(({ language }) => language === now?.code));

  function add() {
    const color = COLORS[settings.languages.length % COLORS.length]!;
    if (now) settings.languages.push({ language: now.code, name: now.name, color });
  }
</script>

{#if now}
  <p>
    <span role="status">You type in <strong>{now.name}</strong>.</span>
    {#if !listed}
      <button class="btn btn-sm" onclick={add}>Give it a colour</button>
    {/if}
  </p>
{/if}
<ColorList
  bind:items={settings.languages}
  label="Colours of languages"
  nameOf={({ language, name }) => name || language}
/>
<div class="fields">
  <label class="check"><input type="checkbox" bind:checked={settings.bar} /> Light the bar</label>
  <label class="check">
    <input type="checkbox" bind:checked={settings.keys} /> Light the keys
  </label>
</div>
<p class="muted">
  Switch to another language to give it a colour as well. Those without one leave the lights as they
  are.
</p>

<style>
  p {
    margin: 0;
    font-size: 0.88rem;
  }
</style>
