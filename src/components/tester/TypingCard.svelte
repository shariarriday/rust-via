<script lang="ts">
  import { onMount } from 'svelte';
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import type { ResolvedLayout } from '$lib/definition/layout';
  import type { LayoutKey } from '$lib/definition/types';
  import type { KeycodeCodec } from '$lib/keycodes/codec';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import {
    chattering,
    heat,
    total,
    type TypingBackend,
    type TypingCounts,
  } from '$lib/typing/stats';
  import { errorMessage } from '$lib/utils/async';

  interface Props {
    controller: KeyboardController;
    layout: ResolvedLayout;
    typing: TypingBackend;
  }

  let { controller, layout, typing }: Props = $props();
  let counts = $state.raw<TypingCounts | null>(null);
  let problem = $state('');
  const worn = $derived(counts ? chattering(counts) : []);
  const presses = $derived(counts ? total(counts) : 0);

  const codec = $derived(controller.codec as KeycodeCodec | null);
  const codeOf = (key: LayoutKey) => controller.keymap[0]?.[key.row]?.[key.col] ?? 0;
  const legend = (code: number) => codec?.describe(code).main ?? '';
  const times = (count: number) => `${count.toLocaleString()} ${count === 1 ? 'press' : 'presses'}`;

  async function follow(change?: Promise<void>) {
    try {
      await change;
      counts = await typing.typingStats();
      problem = '';
    } catch (error) {
      problem = errorMessage(error);
    }
  }

  onMount(() => {
    void follow();
    const timer = setInterval(() => void follow(), 2000);
    return () => clearInterval(timer);
  });
</script>

{#if counts}
  {@const { enabled, since, fix } = counts}
  <section class="card" aria-label="Typing statistics">
    <div class="card-head">
      <h2>Typing statistics</h2>
      <label class="switch">
        <input
          type="checkbox"
          role="switch"
          aria-label="Count key presses"
          checked={enabled}
          onchange={(event) => follow(typing.enableTypingStats(event.currentTarget.checked))}
        />
        {enabled ? 'On' : 'Off'}
      </label>
      <p>
        Counts how often each key is pressed, and finds keys that fire twice. Only the counts are
        kept, on this computer: never what you type, or when.
      </p>
    </div>
    <label class="fix">
      <input
        type="checkbox"
        checked={fix}
        onchange={(event) => follow(typing.fixDoublePresses(event.currentTarget.checked))}
      />
      Ignore the second press of a key that fires twice
    </label>
    {#if presses}
      <p>
        <strong>{times(presses)}</strong> since {new Date(since * 1000).toLocaleDateString()}
        <button class="btn btn-ghost btn-sm" onclick={() => follow(typing.clearTypingStats())}>
          Forget them
        </button>
      </p>
      <KeyboardView {layout} label="Key use" maxUnit={48}>
        {#snippet key(k, box)}
          {@const code = codeOf(k)}
          {@const used = Math.round(heat(counts!, code) * 100)}
          <KeyCap
            {box}
            main={legend(code)}
            title="{legend(code)}: {times(counts!.presses[code] ?? 0)}"
            tint={used ? `color-mix(in srgb, #ff7a3c ${used}%, var(--key-face))` : null}
          />
        {/snippet}
      </KeyboardView>
      {#if worn.length}
        <p>
          These keys fire twice for one press at times. Cleaning or a new switch helps; until then,
          ignore the second press.
        </p>
        <ul aria-label="Keys that fire twice">
          {#each worn as { code, count, presses } (code)}
            <li><strong>{legend(code)}</strong>: {count} of {times(presses)}</li>
          {/each}
        </ul>
      {:else}
        <p class="muted">No key fires twice.</p>
      {/if}
      <p class="muted small">
        Drawn by what each key sends on the first layer. On Windows, other keyboards count too.
      </p>
    {:else if enabled}
      <p class="muted">Nothing counted yet. Type something.</p>
    {/if}
  </section>
{/if}
{#if problem}<p class="error-text" role="alert">{problem}</p>{/if}

<style>
  .card {
    margin-top: 1.25rem;
  }

  .switch {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    margin-left: auto;
    font-weight: 600;
  }

  .fix {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
  }

  .small {
    font-size: 0.85rem;
  }
</style>
