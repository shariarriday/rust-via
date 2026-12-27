<script lang="ts">
  interface Props {
    label: string;
    value: number;
    min: number;
    max: number;
    step?: number;
    unit?: string;
  }

  let { label, value = $bindable(), min, max, step = 1, unit = '' }: Props = $props();
</script>

<label>
  <span class="label">{label}: {value}{unit}</span>
  <input type="range" {min} {max} {step} bind:value />
</label>

<style>
  .label {
    display: block;
    margin-bottom: 0.3rem;
    color: var(--muted);
    font-size: 0.85rem;
  }
</style>
