<script lang="ts">
  import AccessRule from './AccessRule.svelte';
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
      <AccessRule {keyboard} />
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

  code {
    overflow-wrap: anywhere;
  }
</style>
