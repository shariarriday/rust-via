<script lang="ts" generics="T extends Entry">
  import type { Snippet } from 'svelte';
  import Icon from '../common/Icon.svelte';
  import type { Folds } from '$lib/state/folds.svelte';
  import type { Entry } from '$lib/state/matters.svelte';
  import type { Matter } from '$lib/profiles/model';

  // An entry of a list, as one line that unfolds the form for it. The list around it has to
  // have `goThroughLines`, as only one of its lines is a Tab stop.
  interface Props {
    entry: T;
    folds: Folds<T>;
    /** Names it for screen readers, such as `hotkey F1`. */
    name: string;
    matter: Matter | null;
    /** Something else to know about it. */
    note?: string | null;
    /** Whether the note is about something that cannot stay so. */
    clash?: boolean;
    /** Whether it is in use; leave it out for what cannot be turned off. */
    enabled?: boolean | undefined;
    line: Snippet;
    form: Snippet;
  }

  let {
    entry,
    folds,
    name,
    matter,
    note = null,
    clash = false,
    enabled = $bindable(),
    line,
    form,
  }: Props = $props();
  const id = $props.id();
  const open = $derived(folds.isOpen(entry));
  const tabindex = $derived(folds.stop === entry ? 0 : -1);
  const lacks = $derived(
    matter && `${matter.unfinished ? 'Not finished' : 'Cannot be saved'}: ${matter.text}.`,
  );
  const about = $derived([lacks, note].filter(Boolean).join(' '));
  const isWrong = $derived(matter ? !matter.unfinished : clash);
</script>

<li class:off={enabled === false} {@attach folds.line(entry)} onfocusin={() => folds.visit(entry)}>
  <div class="line">
    {#if enabled !== undefined}
      <input
        type="checkbox"
        aria-label="Use {name}"
        data-line="switch"
        {tabindex}
        bind:checked={enabled}
      />
    {/if}
    <button
      class="fold"
      data-line="fold"
      aria-expanded={open}
      aria-controls={open ? `${id}-form` : undefined}
      aria-describedby={about ? `${id}-about` : undefined}
      {tabindex}
      onclick={() => folds.fold(entry, !open)}
    >
      <span class="arrow" class:open><Icon name="down" size={14} /></span>
      {@render line()}
    </button>
    {#if about}
      <span id="{id}-about" class="about" class:muted={!matter} class:error-text={isWrong}>
        {about}
      </span>
    {/if}
  </div>
  {#if open}
    <!-- Whoever is at work here is not done with it, whatever a search finds. Some come right
      into the form, past the line that says what is the matter. -->
    <div
      id="{id}-form"
      class="form"
      role="group"
      aria-label={name[0]?.toUpperCase() + name.slice(1)}
      aria-describedby={about ? `${id}-about` : undefined}
      data-form
      onfocusin={() => folds.fold(entry, true)}
    >
      {@render form()}
    </div>
  {/if}
</li>

<style>
  li {
    border-top: 1px solid var(--border);
  }

  li:first-child {
    border-top: none;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 0.6rem;
  }

  .fold {
    display: flex;
    flex: 1 1 14rem;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem 0.6rem;
    min-width: 0;
    min-height: 2.4rem;
    padding: 0.3rem 0.5rem;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text);
    font: inherit;
    text-align: left;
    overflow-wrap: anywhere;
    cursor: pointer;
  }

  .fold:hover {
    background: var(--surface-2);
  }

  .off .fold > :global(:not(.arrow)) {
    opacity: 0.6;
  }

  .arrow {
    display: inline-flex;
    transform: rotate(-90deg);
  }

  .arrow.open {
    transform: none;
  }

  .about {
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }

  .form {
    padding: 0.2rem 0 0.9rem 1.6rem;
  }

  /* Below the line there, and so in line with it. The switch stays beside it. */
  @media (max-width: 760px) {
    .fold {
      flex-basis: 8rem;
    }

    .about {
      flex-basis: 100%;
      padding: 0 0 0.4rem 1.6rem;
    }
  }
</style>
