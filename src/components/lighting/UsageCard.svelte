<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from '../common/Icon.svelte';
  import UsageMeter from './UsageMeter.svelte';
  import { usageSetup, type Provider } from '$lib/lighting/usage';
  import type { UsageStore } from '$lib/state/usage.svelte';

  let { store, demo }: { store: UsageStore; demo: boolean } = $props();
  const settings = $derived(store.settings);
  const status = $derived(store.status);
  const enabled = $derived(settings.mode !== 'off');
  const task = $derived(settings.metric === 'task');
  let provider = $state<Provider>('claude');
  onMount(() => store.watch());
</script>

<section class="card monitor" aria-labelledby="usage-heading">
  <div class="row">
    <h2 id="usage-heading"><Icon name="bar" /> Usage monitor</h2>
    <select
      aria-label="Monitor source"
      bind:value={settings.mode}
      disabled={!status || store.saving}
    >
      <option value="off">Off</option>
      <option value="claude">Claude Code</option>
      <option value="codex">Codex</option>
      <option value="auto">Follow active app</option>
      <option value="split">Split · Claude and Codex</option>
    </select>
    {#if enabled}
      <select aria-label="Monitor metric" bind:value={settings.metric}>
        <option value="primary">Primary limit</option>
        <option value="secondary">Secondary limit</option>
        <option value="task">Task progress</option>
      </select>
      {#if !task}
        <select aria-label="Quota display" bind:value={settings.remaining}>
          <option value={false}>Used</option>
          <option value={true}>Remaining</option>
        </select>
      {/if}
    {/if}
    {#if store.dirty}
      <div class="actions">
        <button class="btn btn-ghost btn-sm" disabled={store.saving} onclick={() => store.revert()}>
          Cancel
        </button>
        <button
          class="btn btn-primary"
          disabled={!store.valid || store.saving}
          onclick={() => store.save()}
        >
          {demo ? 'Apply demo' : 'Save monitor'}
        </button>
      </div>
    {/if}
  </div>

  {#if !enabled}
    <p>
      Show Claude Code or Codex limits and task progress on the light bar. Requires the NUT65 usage
      extension.
    </p>
  {:else if status}
    {#if store.parts.length}
      <div class="readings">
        {#each store.parts as part (part.name)}
          <div>
            <strong>{part.name} · {part.label}</strong>
            {#if part.reset}<span class="muted">
                Resets {new Date(part.reset * 1000).toLocaleString()}
              </span>{/if}
          </div>
        {/each}
      </div>
      <div class="meter"><UsageMeter parts={store.parts} /></div>
    {:else}
      <p>Waiting for Claude or Codex in the foreground or an active task hook.</p>
    {/if}
    <p>
      {#if demo}
        Sample data only. The desktop app reads live usage.
      {:else if store.dirty}
        Save to start monitoring with these settings.
      {:else if status.paused}
        Paused with profiles. Resume profiles to continue.
      {:else if status.output === 'unsupported'}
        Preview only. This keyboard needs the NUT65 usage firmware extension.
      {:else if status.output === 'error'}
        The keyboard did not accept the usage overlay. Check the firmware and USB connection.
      {:else if status.resting}
        Preview only while this window is active. Switch apps to show the meter on the keyboard.
      {:else if status.output === 'showing'}
        Showing on the keyboard.
      {:else}
        Normal lighting stays on until readings arrive.
      {/if}
      {#if settings.mode === 'auto'}
        Auto follows the foreground app or the latest active CLI hook.{/if}
    </p>

    <div class="options">
      <label>
        <input type="color" bind:value={settings.colors[0]} />
        {task ? 'Progress colour' : 'Normal colour'}
      </label>
      {#if !task}
        <label>
          <input type="color" aria-label="Warning colour" bind:value={settings.colors[1]} /> Warning
          at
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
        Codex limits come from the signed-in Codex CLI on PATH every two minutes. Claude Code
        reports 5-hour and 7-day usage after a response on eligible subscriptions. Missing or
        expired readings stay blank.
      </p>
      <p>
        For Claude limits, merge the statusLine entry into your settings. For task activity, merge
        the hooks for each tool. Keep existing hooks and status commands. Review new Codex hooks
        with <code>/hooks</code>.
      </p>
      <select aria-label="Setup instructions" bind:value={provider}>
        <option value="claude">~/.claude/settings.json</option>
        <option value="codex">~/.codex/hooks.json</option>
      </select>
      <textarea
        aria-label="Usage integration JSON"
        readonly
        rows="7"
        value={usageSetup(status.executable, provider)}></textarea>
      <p>
        Hooks show a moving light during a turn. To report a percentage from a script, run <code>
          "{status.executable}" --usage {provider} 60
        </code>. Use <code>done</code> to clear it.
      </p>
    </details>
  {/if}
  {#if !store.valid}
    <p class="error-text" role="alert">
      Set warning below critical, using whole percentages from 1 to 100.
    </p>
  {/if}
  {#if store.error || status?.problem}
    <p class="error-text" role="alert">{store.error || status?.problem}</p>
  {/if}
</section>

<style>
  .monitor {
    margin-top: 1rem;
    display: grid;
    gap: 0.85rem;
    grid-template-columns: minmax(0, 1fr);
  }
  .row,
  h2,
  .options,
  label,
  .actions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.55rem;
  }
  h2 {
    margin: 0 auto 0 0;
  }
  h2 :global(.icon) {
    color: var(--accent);
  }
  .actions {
    margin-left: auto;
  }
  .readings {
    display: flex;
    gap: 1rem;
  }
  .readings div {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem 0.8rem;
    align-items: baseline;
  }
  .meter {
    height: 0.7rem;
  }
  .options {
    gap: 0.75rem 2rem;
    font-size: 0.9rem;
  }
  input[type='number'] {
    width: 5rem;
  }
  input[type='color'] {
    padding: 0;
    border: none;
    width: 2rem;
    height: 1.8rem;
    background: none;
    cursor: pointer;
  }
  p,
  summary,
  .muted {
    font-size: 0.88rem;
    margin: 0;
  }
  p:not(.error-text) {
    color: var(--muted);
  }
  summary {
    cursor: pointer;
    font-weight: 600;
  }
  details > :not(summary) {
    margin-top: 0.7rem;
  }
  textarea {
    display: block;
    width: 100%;
    font-family: monospace;
    font-size: 0.82rem;
  }
  select {
    max-width: 100%;
  }
  code {
    overflow-wrap: anywhere;
  }
</style>
