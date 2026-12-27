<script lang="ts">
  import CopyButton from './common/CopyButton.svelte';
  import { rulesFile, udevRules } from '$lib/device/access';
  import type { KeyboardRefusal } from '$lib/native';
  import { formatHex } from '$lib/utils/hex';

  interface Props {
    refusal: KeyboardRefusal;
  }

  let { refusal }: Props = $props();
  const { keyboard, reason, system } = $derived(refusal);
</script>

<!-- What to do about a keyboard that is there and cannot be opened. -->
<div class="notice" role="status">
  {#if keyboard}
    <h2>Found your keyboard, but may not open it</h2>
    <p>
      <strong>{keyboard.name}</strong>
      (<code>{formatHex(keyboard.vendorId)}:{formatHex(keyboard.productId)}</code>) is plugged in.
      The system says: “{reason}”.
    </p>
    {#if system === 'linux'}
      <p>Linux most likely needs a rule that lets you use this keyboard:</p>
      <ol>
        <li>
          As the administrator, save these lines as <code>{rulesFile(keyboard)}</code>.
          <pre>{udevRules(keyboard)}</pre>
          <CopyButton
            text={udevRules(keyboard)}
            label="Copy the lines"
            otherwise="Select the lines and copy them."
          />
        </li>
        <li>
          Run <code>sudo udevadm control --reload-rules && sudo udevadm trigger</code>, or restart
          the computer.
        </li>
        <li>Unplug the keyboard and plug it back in. The app connects by itself.</li>
      </ol>
    {:else}
      <p>
        Another program may be using it, such as VIA in a browser or the keyboard's own software.
        Close that program: the app tries again every second.
      </p>
    {/if}
  {:else}
    <h2>Keyboards cannot be reached</h2>
    <p>The system says: “{reason}”. The app keeps trying.</p>
  {/if}
</div>

<style>
  .notice {
    margin-top: 1.25rem;
    padding: 1rem 1.1rem;
    border-radius: var(--radius-sm);
    border: 1px solid var(--border);
    background: var(--surface);
  }

  ol {
    display: grid;
    gap: 0.6rem;
    margin: 0;
    padding-left: 1.2rem;
  }

  li {
    min-width: 0;
  }

  code {
    overflow-wrap: anywhere;
  }

  pre {
    margin: 0.5rem 0;
    padding: 0.6rem 0.7rem;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    font-family: var(--mono);
    font-size: 0.8rem;
    overflow-x: auto;
    user-select: all;
  }
</style>
