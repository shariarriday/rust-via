<script lang="ts">
  import AdviceList from '../common/AdviceList.svelte';
  import type { Advice } from '$lib/keycodes/check';

  interface Props {
    advice: readonly Advice[];
    /** Shows what a piece of advice is about. */
    onshow: (advice: Advice) => void;
  }

  let { advice, onshow }: Props = $props();
  const count = $derived(advice.length === 1 ? 'One thing' : `${advice.length} things`);
</script>

<AdviceList
  items={advice}
  summary="{count} in this keymap may be a mistake"
  label="Possible mistakes"
  {onshow}
/>
