<script lang="ts">
  import AccessHelp from '../AccessHelp.svelte';
  import AccessRule from '../AccessRule.svelte';
  import CopyButton from '../common/CopyButton.svelte';
  import type { Task } from './task.svelte';
  import { summary, WORDS } from '$lib/app/check';
  import type { CheckLine } from '$lib/app/model';
  import type { AppStore } from '$lib/state/app.svelte';

  // Which parts of the app work on this computer, and what to do about the others.
  interface Props {
    app: AppStore;
    task: Task;
  }

  /** How often to look whether something was found out, such as that a key has come. */
  const LOOK_MS = 500;

  let { app, task }: Props = $props();
  let lines = $state.raw<readonly CheckLine[]>([]);
  let report = $state('');
  const open = $derived(lines.length > 0);

  const check = () =>
    task.run('Checking', async () => {
      lines = await app.checkEverything(true);
    });

  const write = () =>
    task.run('Writing the report', async () => {
      report = await app.problemReport();
    });

  $effect(() => {
    if (!open) return;
    const look = async () => (lines = await app.checkEverything(false).catch(() => lines));
    const timer = setInterval(() => void (document.hidden || look()), LOOK_MS);
    return () => clearInterval(timer);
  });
</script>

<section class="card" aria-label="Does everything work here?">
  <div class="card-head">
    <h2>Does everything work here?</h2>
    <p>
      When a hotkey does nothing, this tells which part is at fault. Looking changes nothing: no key
      is pressed, nothing is muted, and what is in the clipboard is not read.
    </p>
  </div>
  {#if open}
    <p role="status">{summary(lines)}</p>
    <ul aria-label="Parts of the app">
      {#each lines as { name, state, text, help } (name)}
        <li class={state}>
          <strong>{name}</strong>
          <span class="state">{WORDS[state]}</span>
          <span class="text">{text}</span>
          {#if help?.access}
            <div class="help"><AccessHelp refusal={help.access} /></div>
          {:else if help?.rule}
            <details class="help">
              <summary>Let the app read the keys</summary>
              <AccessRule keyboard={help.rule} />
            </details>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  <div class="row">
    <button class="btn" disabled={task.busy} onclick={check}>
      {open ? 'Check again' : 'Check everything'}
    </button>
    {#if open}
      <button class="btn" disabled={task.busy} onclick={write}>Copy a problem report…</button>
    {/if}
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
  }

  .row + p {
    margin-top: 0.9rem;
  }

  ul {
    margin: 0 0 1rem;
    padding: 0;
    list-style: none;
  }

  li {
    display: grid;
    grid-template-columns: 10rem 8rem minmax(0, 1fr);
    gap: 0.1rem 0.8rem;
    padding: 0.5rem 0;
    border-top: 1px solid var(--border);
  }

  .text {
    overflow-wrap: anywhere;
  }

  .help {
    grid-column: 1 / -1;
  }

  summary {
    cursor: pointer;
  }

  .works .state {
    color: var(--success);
  }

  .fails .state {
    color: var(--danger);
    font-weight: 600;
  }

  .unused,
  .checking {
    color: var(--muted);
  }

  .unused strong {
    font-weight: 500;
  }

  textarea {
    display: block;
    width: 100%;
    margin-bottom: 0.6rem;
    font-family: var(--mono);
    font-size: 0.8rem;
  }

  @media (max-width: 760px) {
    li {
      grid-template-columns: 1fr auto;
    }

    .text {
      grid-column: 1 / -1;
    }
  }
</style>
