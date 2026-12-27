<script lang="ts">
  interface Props {
    /** `30`, `+5`, `-5` or `mute`, which may say which way: `mute on`. */
    value: string;
    /** Leaves out what depends on how things are. */
    explicit?: boolean;
  }

  let { value = $bindable(), explicit = false }: Props = $props();
  const mutes = $derived(value.startsWith('mute'));
  const kind = $derived(mutes ? value : /^[+-]/.test(value) ? value[0]! : '=');
  const amount = $derived(mutes ? '5' : value.replace(/^[+-]/, ''));

  function set(kind: string, amount: string) {
    value = kind.startsWith('mute') ? kind : `${kind === '=' ? '' : kind}${amount}`;
  }
</script>

<span class="volume">
  <select
    aria-label="Action value"
    value={kind}
    onchange={(event) => set(event.currentTarget.value, amount)}
  >
    <option value="+">Louder by</option>
    <option value="-">Quieter by</option>
    <option value="=">Exactly</option>
    {#if !explicit}<option value="mute">Mute, or not</option>{/if}
    <option value="mute on">Mute</option>
    <option value="mute off">Unmute</option>
  </select>
  {#if !mutes}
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
