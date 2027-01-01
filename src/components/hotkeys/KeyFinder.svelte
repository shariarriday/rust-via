<script lang="ts">
  import { tellKeys } from '$lib/profiles/check';
  import type { Hotkey } from '$lib/profiles/hotkeys';
  import type { Profile } from '$lib/profiles/model';
  import { KeyRecorder } from '$lib/state/key-recorder.svelte';
  import { onWindows } from '$lib/utils/system';

  // Finds hotkeys by their words, or by pressing their keys.
  interface Props {
    words: string;
    /** The keys that were pressed, such as `Ctrl+F1`; empty for any. */
    keys: string;
    hotkeys: readonly Hotkey[];
    profiles: readonly Profile[];
    /** Goes to the first one that was found. */
    onfound: () => void;
  }

  let { words = $bindable(), keys = $bindable(), hotkeys, profiles, onfound }: Props = $props();
  let button = $state<HTMLButtonElement>();
  const recorder = new KeyRecorder((pressed) => {
    keys = pressed;
    words = '';
  });

  function listen() {
    recorder.start();
    // Not every browser gives a button the focus when it is clicked.
    button?.focus();
  }
</script>

<div class="find">
  <input
    type="search"
    aria-label="Find a hotkey"
    placeholder="Find…"
    bind:value={words}
    oninput={() => (keys = '')}
    onkeydown={(event) => event.key === 'Enter' && !event.isComposing && onfound()}
  />
  <button
    class="btn btn-sm"
    title="Find a hotkey by pressing its keys"
    bind:this={button}
    onclick={listen}
    onkeydown={recorder.onkeydown}
    onkeyup={recorder.onkeyup}
    onblur={recorder.stop}
  >
    {recorder.recording ? 'Press keys…' : 'Press its keys'}
  </button>
</div>
{#if keys}
  <p role="status">
    {tellKeys(keys, hotkeys, profiles, onWindows())}
    <button class="btn btn-ghost btn-sm" onclick={() => (keys = '')}>Show all hotkeys</button>
  </p>
{/if}

<style>
  .find {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin-left: auto;
  }
</style>
