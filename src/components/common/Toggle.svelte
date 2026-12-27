<script lang="ts">
  interface Props {
    label: string;
    on: boolean;
    /** Changes it, or says why not. */
    onturn: (on: boolean) => Promise<void>;
  }

  let { label, on, onturn }: Props = $props();

  async function turn(input: HTMLInputElement) {
    await onturn(input.checked);
    // How it really is, also when that failed.
    input.checked = on;
  }
</script>

<label>
  <input
    type="checkbox"
    role="switch"
    checked={on}
    onchange={(event) => turn(event.currentTarget)}
  />
  {label}
</label>

<style>
  label {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    font-weight: 600;
  }
</style>
