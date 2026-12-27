<script lang="ts">
  import type { EditorProps } from './editors';
  import LightStrip from '../lighting/LightStrip.svelte';
  import { drawFrame } from '$lib/lighting/strip';
  import {
    meters,
    stripMeters,
    usageSetup,
    type Provider,
    type UsageReadings,
    type UsageSettings,
  } from '$lib/plugins/usage';

  let { draft, plugin }: EditorProps = $props();
  const settings = $derived(draft.settings as UsageSettings);
  const readings = $derived(plugin.readings as UsageReadings);
  const parts = $derived(meters(settings, readings));
  const task = $derived(settings.metric === 'task');
  let provider = $state<Provider>('claude');
</script>

<div class="row">
  <select aria-label="Show" bind:value={settings.mode}>
    <option value="split">Claude and Codex side by side</option>
    <option value="claude">Claude Code</option>
    <option value="codex">Codex</option>
    <option value="auto">Whichever is in use</option>
  </select>
  <select aria-label="Measure" bind:value={settings.metric}>
    <option value="primary">Primary limit</option>
    <option value="secondary">Secondary limit</option>
    <option value="task">Task progress</option>
  </select>
  {#if !task}
    <select aria-label="Fill with" bind:value={settings.remaining}>
      <option value={false}>What is used</option>
      <option value={true}>What remains</option>
    </select>
  {/if}
</div>

{#if parts.length}
  <div class="readings">
    {#each parts as part (part.name)}
      <div>
        <strong>{part.name} · {part.label}</strong>
        {#if part.reset}
          <span class="muted">Resets {new Date(part.reset * 1000).toLocaleString()}</span>
        {/if}
      </div>
    {/each}
  </div>
  <div class="meter">
    <LightStrip colors={drawFrame({ meters: stripMeters(parts) }, 80)} />
  </div>
{:else}
  <p class="muted">Waiting for Claude or Codex to be in front, or to work on a task.</p>
{/if}

<div class="row">
  <label>
    <input type="color" bind:value={settings.colors[0]} />
    {task ? 'Progress colour' : 'Normal colour'}
  </label>
  {#if !task}
    <label>
      <input type="color" aria-label="Warning colour" bind:value={settings.colors[1]} />
      Warning at
      <input
        type="number"
        aria-label="Warning threshold"
        min="1"
        max="99"
        bind:value={settings.warning}
      />% used
    </label>
    <label>
      <input type="color" aria-label="Critical colour" bind:value={settings.colors[2]} />
      Critical at
      <input
        type="number"
        aria-label="Critical threshold"
        min="2"
        max="100"
        bind:value={settings.critical}
      />% used
    </label>
  {/if}
</div>

<details>
  <summary>Connect Claude Code and Codex</summary>
  <p>
    Codex limits come from the signed-in Codex CLI on PATH every two minutes. Claude Code reports
    its 5-hour (primary) and weekly (secondary) limits after a response, on subscriptions that have
    them. Missing or expired readings stay blank.
  </p>
  <p>
    For Claude limits, merge the statusLine entry into your settings. For task progress, merge the
    hooks of each tool. Keep the hooks and status commands you already have, and review new Codex
    hooks with <code>/hooks</code>.
  </p>
  <select aria-label="Setup instructions" bind:value={provider}>
    <option value="claude">~/.claude/settings.json</option>
    <option value="codex">~/.codex/hooks.json</option>
  </select>
  <textarea
    aria-label="Usage integration JSON"
    readonly
    rows="7"
    value={usageSetup(readings.executable, provider)}></textarea>
  <p>
    Hooks show a moving light while a task runs. To report a percentage from a script, run
    <code>"{readings.executable}" --usage {provider} 60</code>, and <code>done</code> to clear it.
  </p>
</details>

<style>
  .row,
  label,
  .readings {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.55rem;
  }

  .row {
    gap: 0.75rem 1.2rem;
    font-size: 0.9rem;
  }

  .readings div {
    flex: 1;
    min-width: 12rem;
  }

  .readings .muted {
    font-size: 0.85rem;
  }

  .meter {
    height: 0.7rem;
  }

  input[type='number'] {
    width: 5rem;
  }

  select {
    max-width: 100%;
  }

  summary {
    font-size: 0.88rem;
    font-weight: 600;
    cursor: pointer;
  }

  details p {
    color: var(--muted);
    font-size: 0.88rem;
  }

  textarea {
    display: block;
    width: 100%;
    margin-top: 0.7rem;
    font-size: 0.82rem;
  }

  code {
    overflow-wrap: anywhere;
  }
</style>
