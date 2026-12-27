<script lang="ts">
  interface Props {
    text: string;
    label: string;
    /** What to do when the clipboard cannot be used. */
    otherwise?: string;
  }

  let { text, label, otherwise = 'Select the text and copy it.' }: Props = $props();
  let last = $state.raw<{ text: string; copied: boolean } | null>(null);
  // What was copied before the text changed says nothing about this one.
  const copied = $derived(last?.text === text ? last.copied : null);

  async function copy() {
    const now = text;
    const worked = await navigator.clipboard.writeText(now).then(
      () => true,
      () => false,
    );
    last = { text: now, copied: worked };
  }
</script>

<button class="btn btn-sm" onclick={copy}>{label}</button>
<span class="muted" aria-live="polite">
  {copied === null ? '' : copied ? 'Copied.' : otherwise}
</span>
