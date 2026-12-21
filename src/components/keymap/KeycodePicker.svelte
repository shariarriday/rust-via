<script lang="ts">
  import KeycodeComposer from './KeycodeComposer.svelte';
  import type { KeycodeCodec } from '$lib/keycodes/codec';
  import { searchPickerItems } from '$lib/keycodes/search';

  interface Props {
    codec: KeycodeCodec;
    /** Keycode of the selected key, if any. */
    current: number | null;
    layerCount: number;
    disabled?: boolean;
    onpick: (code: number) => void;
  }

  let { codec, current, layerCount, disabled = false, onpick }: Props = $props();

  const ADVANCED = 'advanced';
  let category = $state('basic');
  let query = $state('');

  const categories = $derived(codec.categories());
  const activeCategory = $derived(
    category === ADVANCED || categories.some((c) => c.id === category)
      ? category
      : (categories[0]?.id ?? ADVANCED),
  );

  const items = $derived(
    query.trim()
      ? searchPickerItems(categories, query)
      : (categories.find((c) => c.id === activeCategory)?.items ?? []),
  );
</script>

<div class="picker">
  <div class="picker-head">
    <div class="chip-tabs" role="group" aria-label="Keycode category">
      {#each categories as c (c.id)}
        <button
          class="chip"
          class:active={!query && activeCategory === c.id}
          aria-pressed={!query && activeCategory === c.id}
          onclick={() => {
            category = c.id;
            query = '';
          }}
        >
          {c.label}
        </button>
      {/each}
      <button
        class="chip"
        class:active={!query && activeCategory === ADVANCED}
        aria-pressed={!query && activeCategory === ADVANCED}
        onclick={() => {
          category = ADVANCED;
          query = '';
        }}
      >
        Advanced
      </button>
    </div>
    <input
      type="search"
      class="search"
      placeholder="Search keycodes…"
      aria-label="Search keycodes"
      bind:value={query}
    />
  </div>

  {#if !query.trim() && activeCategory === ADVANCED}
    {#key current}
      <KeycodeComposer {codec} {current} {layerCount} {disabled} {onpick} />
    {/key}
  {:else if items.length === 0}
    <p class="muted empty">No keycodes match “{query}”.</p>
  {:else}
    <div class="grid" role="group" aria-label="Keycodes">
      {#each items as item (item.code)}
        <button
          class="item"
          class:current={item.code === current}
          title={item.title}
          aria-label={item.title}
          {disabled}
          onclick={() => onpick(item.code)}
        >
          {#if item.sublabel}<span class="sub">{item.sublabel}</span>{/if}
          <span class="label">{item.label}</span>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .picker-head {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 0.9rem;
  }

  .search {
    min-width: 220px;
    flex: 0 1 280px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(64px, 1fr));
    gap: 8px;
    max-height: 360px;
    overflow-y: auto;
    padding: 2px 4px 6px 2px;
  }

  .item {
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    min-height: 52px;
    padding: 4px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: linear-gradient(180deg, var(--key-face-hi), var(--key-face));
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.06),
      0 2px 0 var(--key-skirt),
      0 3px 6px rgb(0 0 0 / 0.2);
    color: var(--key-text);
    font: inherit;
    cursor: pointer;
    text-align: center;
    transition:
      border-color 90ms ease,
      transform 90ms ease;
  }

  .item:hover:not(:disabled) {
    border-color: var(--accent);
    transform: translateY(-1px);
  }

  .item:active:not(:disabled) {
    transform: translateY(1px);
  }

  .item:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .item.current {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .label {
    font-size: 0.85rem;
    font-weight: 600;
    line-height: 1.15;
    word-break: break-word;
  }

  .sub {
    font-size: 0.7rem;
    color: var(--muted);
  }

  .empty {
    padding: 1rem 0;
  }
</style>
