<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import {
    programOf,
    suggestApps,
    type AppList,
    type Fills,
    type InstalledApp,
    type Suggestion,
  } from '$lib/profiles/apps';

  // A field for a program, which suggests the apps there are by the names people know. Not a
  // `datalist`: whether that shows `Word` beside the WINWORD.EXE it fills in is up to the browser.
  interface Props extends Omit<HTMLInputAttributes, 'value'> {
    value: string;
    apps?: AppList | undefined;
    /** What choosing one fills in. */
    fills: Fills;
    /** Programs seen lately. */
    recent?: readonly string[];
  }

  let { value = $bindable(), apps, fills, recent = [], ...rest }: Props = $props();
  const id = $props.id();
  const NONE: readonly InstalledApp[] = [];
  const all = $derived(apps?.all ?? NONE);
  let open = $state(false);
  /** The suggestion that Enter takes; -1 for none. In a new list, others have its place. */
  let active = $derived.by(() => {
    void all;
    return -1;
  });
  const found = $derived(open ? suggestApps(all, value, fills, recent) : []);

  function show(at = -1) {
    open = true;
    active = at;
  }

  function hide() {
    open = false;
    active = -1;
  }

  function choose(one: Suggestion) {
    value = one.value;
    hide();
  }

  /** Finds the program that was meant, also for somebody who is quicker than the list. */
  async function resolve() {
    if (fills !== 'program') return;
    value = programOf(all, value);
    const typed = value;
    await apps?.refresh();
    if (value === typed) value = programOf(all, typed);
  }

  function onkeydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    const last = found.length - 1;
    if (event.key === 'ArrowDown') show(active < last ? active + 1 : 0);
    else if (event.key === 'ArrowUp') show(active > 0 ? active - 1 : Math.max(last, 0));
    else if (event.key === 'Enter' && found[active]) choose(found[active]);
    else if (event.key === 'Escape' && found.length) hide();
    else {
      // The form around it may empty the field, which is no wish for the whole list. And Tab
      // would move to the list, which is gone as soon as the field is left.
      if (event.key === 'Enter' || event.key === 'Tab') hide();
      return;
    }
    // Otherwise Enter would send the form, and Esc close the dialog around it.
    event.preventDefault();
    event.stopPropagation();
  }
</script>

<div class="field">
  <input
    {...rest}
    type="text"
    role="combobox"
    autocomplete="off"
    aria-autocomplete="list"
    aria-expanded={found.length > 0}
    aria-controls={found.length ? id : undefined}
    aria-activedescendant={found[active] ? `${id}-${active}` : undefined}
    bind:value
    onfocus={() => void apps?.refresh()}
    onclick={() => show()}
    oninput={() => show()}
    onchange={() => void resolve()}
    onblur={hide}
    {onkeydown}
  />
  {#if found.length}
    <!-- Wherever the mouse goes down, also on the scrollbar, the field keeps the focus: without
      it the list would be gone. -->
    <ul
      {id}
      role="listbox"
      tabindex="-1"
      aria-label="Apps"
      onmousedown={(event) => event.preventDefault()}
    >
      {#each found as one, index (index)}
        <li
          id="{id}-{index}"
          role="option"
          tabindex="-1"
          aria-selected={index === active}
          onmousedown={() => choose(one)}
          {@attach index === active && ((option) => option.scrollIntoView({ block: 'nearest' }))}
        >
          {one.name}
          {#if one.hint}<span class="muted">{one.hint}</span>{/if}
        </li>
      {/each}
    </ul>
  {/if}
  <span class="sr-only" aria-live="polite">
    {found.length ? `${found.length} ${found.length > 1 ? 'apps' : 'app'} to choose from` : ''}
  </span>
</div>

<style>
  .field {
    position: relative;
    flex: 1 1 12rem;
    min-width: 0;
  }

  input {
    width: 100%;
  }

  ul {
    position: absolute;
    z-index: 20;
    top: calc(100% + 0.25rem);
    left: 0;
    right: 0;
    max-height: 16rem;
    margin: 0;
    padding: 0.25rem;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    background: var(--surface);
    box-shadow: var(--shadow);
    list-style: none;
    overflow-y: auto;
  }

  li {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    column-gap: 1rem;
    padding: 0.3rem 0.5rem;
    border-radius: 6px;
    cursor: pointer;
    overflow-wrap: anywhere;
  }

  li:hover {
    background: var(--surface-2);
  }

  li[aria-selected='true'] {
    background: var(--accent-soft);
    /* High contrast modes drop backgrounds. */
    outline: 1px solid var(--accent);
  }

  li .muted {
    font-size: 0.85rem;
  }
</style>
