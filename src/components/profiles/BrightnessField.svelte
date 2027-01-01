<script lang="ts">
  interface Props {
    /** `40`, `+10` or `-10`. */
    value: string;
  }

  let { value = $bindable() }: Props = $props();
  const kind = $derived(/^[+-]/.test(value) ? value[0]! : '=');
  const amount = $derived(value.replace(/^[+-]/, ''));

  const set = (kind: string, amount: string) => (value = (kind === '=' ? '' : kind) + amount);
</script>

<span class="brightness">
  <select
    aria-label="Action value"
    value={kind}
    onchange={(event) => set(event.currentTarget.value, amount)}
  >
    <option value="+">Brighter by</option>
    <option value="-">Darker by</option>
    <option value="=">Exactly</option>
  </select>
  <input
    type="number"
    aria-label="Brightness in percent"
    min="1"
    max="100"
    value={amount}
    oninput={(event) => set(kind, event.currentTarget.value)}
  /> %
</span>

<style>
  .brightness {
    display: flex;
    flex: 1 1 7rem;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  input {
    width: 4.5rem;
  }
</style>
