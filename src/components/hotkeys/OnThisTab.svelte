<script lang="ts" module>
  /** The cards of the Hotkeys tab. Each has a heading with this id, which can take the focus. */
  export const CARDS = {
    hotkeys: 'the-hotkeys',
    trying: 'try-them-here',
    automations: 'the-automations',
    macros: 'the-computer-macros',
    snippets: 'the-text-shortcuts',
  } as const;
</script>

<script lang="ts">
  import type { ProfilesStore } from '$lib/state/profiles.svelte';

  // Leads to each card, as a long list pushes the others out of sight.
  interface Props {
    store: ProfilesStore;
  }

  let { store }: Props = $props();
  const cards = $derived([
    { id: CARDS.hotkeys, label: 'Hotkeys', count: store.bindings.length },
    { id: CARDS.trying, label: 'Try them here' },
    { id: CARDS.automations, label: 'Automations', count: store.rules.length },
    { id: CARDS.macros, label: 'Computer macros', count: store.macros.length },
    { id: CARDS.snippets, label: 'Text shortcuts', count: store.snippets.length },
  ]);
</script>

<nav class="chip-tabs" aria-label="On this tab">
  {#each cards as { id, label, count } (id)}
    <a class="chip" href="#{id}">{label}{count === undefined ? '' : ` ${count}`}</a>
  {/each}
</nav>

<style>
  nav {
    margin-bottom: 1rem;
  }

  .chip {
    text-decoration: none;
  }
</style>
