<script lang="ts">
  import type { EditorProps } from './editors';
  import RangeField from '../common/RangeField.svelte';
  import { SIGNAL_COLORS, signalHooks, type SignalSettings } from '$lib/plugins/signals';
  import { errorMessage } from '$lib/utils/async';

  let { draft, plugin, store }: EditorProps = $props();
  const settings = $derived(draft.settings as SignalSettings);
  const { executable } = $derived(plugin.readings as { executable: string });
  let color = $state<string>('red');
  let problem = $state('');

  async function send(...words: string[]) {
    try {
      // The keys show the user's own lighting while this window is in front, except for this.
      await store.show(plugin.id);
      await store.signal(words);
      problem = '';
    } catch (error) {
      problem = errorMessage(error);
    }
  }
</script>

<div class="try">
  <select aria-label="Signal colour" bind:value={color}>
    {#each SIGNAL_COLORS as name (name)}<option>{name}</option>{/each}
  </select>
  <button class="btn btn-sm" onclick={() => send(color)}>Flash</button>
  <button class="btn btn-sm" onclick={() => send(color, 'stay')}>Flash and stay</button>
  <button class="btn btn-ghost btn-sm" onclick={() => send('off')}>End it</button>
</div>
{#if problem}<p class="error-text" role="alert">{problem}</p>{/if}

<div class="fields">
  <RangeField label="Flashes" min={1} max={20} bind:value={settings.flashes} />
  <label class="check">
    <input type="checkbox" bind:checked={settings.keys} /> Flash the keys too
  </label>
</div>

<p class="muted">
  Any script can do the same: run <code>"{executable}" --signal {color}</code>. A colour such as
  <code>#ff8800</code> works too, add <code>stay</code> to leave the light on, and
  <code>--signal off</code> ends it.
</p>
<details>
  <summary>Let Claude Code flash when it is done or needs you</summary>
  <p class="muted">Merge this into <code>~/.claude/settings.json</code>:</p>
  <textarea aria-label="Signal hooks JSON" readonly rows="8" value={signalHooks(executable)}
  ></textarea>
</details>

<style>
  .try {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  p {
    margin: 0;
    font-size: 0.88rem;
  }

  details p {
    margin: 0.5rem 0;
  }

  summary {
    font-size: 0.88rem;
    font-weight: 600;
    cursor: pointer;
  }

  textarea {
    width: 100%;
    font-size: 0.82rem;
  }

  code {
    overflow-wrap: anywhere;
  }
</style>
