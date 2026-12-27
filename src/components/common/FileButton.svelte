<script lang="ts">
  import type { Snippet } from 'svelte';

  interface Props {
    children: Snippet;
    onfile: (file: File) => void;
    /** What to call it, when the button's text does not say enough. */
    label?: string;
    primary?: boolean;
    disabled?: boolean;
  }

  let { children, onfile, label, primary = false, disabled = false }: Props = $props();

  function choose(input: HTMLInputElement) {
    const file = input.files?.[0];
    // So the same file can be chosen again.
    input.value = '';
    if (file) onfile(file);
  }
</script>

<!-- Lets the user choose a JSON file. -->
<label class="btn" class:btn-primary={primary} class:disabled>
  {@render children()}
  <input
    type="file"
    accept=".json,application/json"
    aria-label={label}
    {disabled}
    onchange={(event) => choose(event.currentTarget)}
  />
</label>

<style>
  label {
    position: relative;
    overflow: hidden;
  }

  input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }

  /* The input that has the focus cannot be seen. */
  label:has(input:focus-visible) {
    outline: 2px solid transparent;
    outline-offset: 2px;
    box-shadow: var(--focus-ring);
  }

  .disabled {
    opacity: 0.5;
    pointer-events: none;
  }
</style>
