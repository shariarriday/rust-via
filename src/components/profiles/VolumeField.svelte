<script lang="ts">
  interface Props {
    /** `30`, `+5`, `-5` or `mute`. */
    value: string;
  }

  let { value = $bindable() }: Props = $props();
  const kind = $derived(value === 'mute' ? 'mute' : /^[+-]/.test(value) ? value[0]! : '=');
  const amount = $derived(value.replace(/^[+-]/, ''));

  function set(kind: string, amount: string) {
    value = kind === 'mute' ? 'mute' : `${kind === '=' ? '' : kind}${amount}`;
  }
</script>

<span class="volume">
  <select
    aria-label="Action value"
    value={kind}
    onchange={(event) => set(event.currentTarget.value, value === 'mute' ? '5' : amount)}
  >
    <option value="+">Louder by</option>
    <option value="-">Quieter by</option>
    <option value="=">Exactly</option>
    <option value="mute">Mute, or not</option>
  </select>
  {#if kind !== 'mute'}
    <input
      type="number"
      aria-label="Volume in percent"
      min="0"
      max="100"
      value={amount}
      oninput={(event) => set(kind, event.currentTarget.value)}
    /> %
  {/if}
</span>

<style>
  .volume {
    display: flex;
    flex: 1 1 7rem;
    align-items: center;
    gap: 0.4rem;
  }

  input {
    width: 4.5rem;
  }
</style>
