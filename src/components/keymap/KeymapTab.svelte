<script lang="ts">
  import KeyboardView from '../keyboard/KeyboardView.svelte';
  import KeyCap from '../keyboard/KeyCap.svelte';
  import ComputerKeyCard from './ComputerKeyCard.svelte';
  import KeycodePicker from './KeycodePicker.svelte';
  import KeymapCheck from './KeymapCheck.svelte';
  import LayerOverlayCard from './LayerOverlayCard.svelte';
  import { gridLayout, resolveLayout } from '$lib/definition/layout';
  import type { LayoutKey } from '$lib/definition/types';
  import { keycodeNameForCode } from '$lib/keycodes/browser';
  import { checkKeymap, type Advice } from '$lib/keycodes/check';
  import type { KeycodeCodec, KeyLegend } from '$lib/keycodes/codec';
  import type { LayerBackend } from '$lib/layers/model';
  import { computerLegend } from '$lib/profiles/computer-keys';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    controller: KeyboardController;
    /** Only the desktop app has them. */
    profiles?: ProfilesStore | null;
    plugins: PluginsStore;
    toasts: ToastStore;
    /** The desktop app's core. */
    native?: LayerBackend | null;
  }

  let { controller, profiles = null, plugins, toasts, native = null }: Props = $props();

  let layer = $state(0);
  let selectedIndex = $state<number | null>(null);
  let capturing = $state(false);
  /** The next key that is clicked trades places with the selected one. */
  let swapping = $state(false);

  const definition = $derived(controller.definition);
  const codec = $derived(controller.codec as KeycodeCodec);
  const layerCount = $derived(controller.info?.layerCount ?? controller.keymap.length);
  const layout = $derived(resolveLayout(definition?.keys ?? [], controller.layoutOptions));
  const hidden = $derived(gridLayout(layout.stackedKeys, 15));
  const order = $derived([...layout.keys, ...layout.stackedKeys]);
  const selected = $derived(order.find((key) => key.index === selectedIndex) ?? null);
  const selectedCode = $derived(selected ? keycodeAt(selected) : null);
  const advice = $derived(
    checkKeymap({
      keymap: controller.keymap,
      codec,
      keys: order,
      baseLayers: controller.model.baseLayers,
      macros: controller.macros,
    }),
  );
  const references = $derived(profiles?.references(plugins.plugins));

  function keycodeAt(key: LayoutKey): number {
    return controller.keymap[layer]?.[key.row]?.[key.col] ?? 0;
  }

  /** What a key does, also when the computer does it. */
  function legendOf(code: number): KeyLegend {
    const onComputer =
      profiles && references && computerLegend(code, codec, profiles.finished, references);
    return onComputer ?? codec.describe(code);
  }

  function show({ layer: on, key }: Advice) {
    layer = on;
    swapping = false;
    selectedIndex = order.find((k) => k.row === key?.row && k.col === key.col)?.index ?? null;
  }

  function select(key: LayoutKey) {
    if (swapping && selected) {
      swapping = false;
      const [a, b] = [selected, key];
      const [codeA, codeB] = [keycodeAt(a), keycodeAt(b)];
      void controller.setKeys([
        { layer, row: a.row, col: a.col, keycode: codeB },
        { layer, row: b.row, col: b.col, keycode: codeA },
      ]);
      selectedIndex = null;
      return;
    }
    selectedIndex = selectedIndex === key.index ? null : key.index;
  }

  /** Shows the layer it was copied to, where a mistake can be undone. */
  async function copyLayer(select: HTMLSelectElement) {
    const to = Number(select.value);
    const from = layer;
    select.value = '';
    layer = to;
    await controller.copyLayer(from, to);
  }

  async function assign(code: number) {
    const key = selected;
    if (!key) return;
    const position = order.indexOf(key);
    selectedIndex = order[position + 1]?.index ?? null;
    if (selectedIndex === null) capturing = false;
    await controller.setKeycode(layer, key.row, key.col, code);
  }

  function onWindowKeydown(event: KeyboardEvent) {
    const target = event.target;
    if (
      target instanceof Element &&
      target.closest('input:not([type="checkbox"]), select, textarea')
    )
      return;
    if (!capturing || !selected) {
      travel(event);
      return;
    }
    const name = keycodeNameForCode(event.code);
    if (!name) return;
    event.preventDefault();
    void assign(codec.parse(name));
  }
  /** Ctrl+Z, and Ctrl+Y or Ctrl+Shift+Z. */
  function travel(event: KeyboardEvent) {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    const key = event.key.toLowerCase();
    if (key !== 'z' && key !== 'y') return;
    event.preventDefault();
    void (key === 'z' && !event.shiftKey ? controller.undo() : controller.redo());
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="toolbar">
  <div class="chip-tabs" role="group" aria-label="Layer">
    {#each { length: layerCount }, index (index)}
      <button
        class="chip"
        class:active={layer === index}
        aria-pressed={layer === index}
        title={controller.model.layerNames[index]}
        onclick={() => (layer = index)}
      >
        Layer {index}
        <!-- Told by the title already. -->
        <small aria-hidden="true">{controller.model.layerNames[index]}</small>
      </button>
    {/each}
  </div>
  <div class="edits" role="group" aria-label="Edit keys">
    <button
      class="btn btn-sm"
      title="Undo (Ctrl+Z)"
      disabled={!controller.canUndo}
      onclick={() => controller.undo()}
    >
      Undo
    </button>
    <button
      class="btn btn-sm"
      title="Redo (Ctrl+Y)"
      disabled={!controller.canRedo}
      onclick={() => controller.redo()}
    >
      Redo
    </button>
    <button
      class="btn btn-sm"
      class:active={swapping}
      aria-pressed={swapping}
      disabled={!selected}
      title="Let the selected key trade places with another one"
      onclick={() => (swapping = !swapping)}
    >
      Swap
    </button>
    <select aria-label="Copy layer {layer} to" onchange={(event) => copyLayer(event.currentTarget)}>
      <option value="">Copy layer to…</option>
      {#each { length: layerCount }, index (index)}
        {#if index !== layer}
          <option value={index}>{controller.model.layerTitle(index)}</option>
        {/if}
      {/each}
    </select>
  </div>
  <label class="capture" title="Assign keys by pressing them on your computer's keyboard">
    <input type="checkbox" bind:checked={capturing} />
    Assign by pressing keys
  </label>
</div>

<div class="stage">
  <KeyboardView {layout} label="Layer {layer} keymap">
    {#snippet key(k, box)}
      {@const legend = legendOf(keycodeAt(k))}
      <KeyCap
        {box}
        main={legend.main}
        top={legend.top}
        title={legend.title}
        kind={legend.kind}
        selected={selectedIndex === k.index}
        onclick={() => select(k)}
        testId="key-{k.row}-{k.col}"
      />
    {/snippet}
  </KeyboardView>

  {#if hidden.keys.length > 0}
    <details class="hidden-keys card">
      <summary>
        Hidden matrix positions <span class="muted">({hidden.keys.length})</span>
      </summary>
      <p class="muted">
        The layout file stacks these positions underneath other keys, so most tools cannot show
        them. They usually have no physical switch, but you can remap them here.
      </p>
      <KeyboardView layout={hidden} label="Hidden matrix positions" maxUnit={48} chrome="flat">
        {#snippet key(k, box)}
          {@const legend = legendOf(keycodeAt(k))}
          <KeyCap
            {box}
            main={legend.main}
            top={legend.top}
            title="Row {k.row}, column {k.col}. {legend.title}"
            kind={legend.kind}
            selected={selectedIndex === k.index}
            onclick={() => select(k)}
            testId="key-{k.row}-{k.col}"
          />
        {/snippet}
      </KeyboardView>
    </details>
  {/if}
</div>

<KeymapCheck {advice} onshow={show} />

<div class="card picker-card">
  <div class="selection" aria-live="polite">
    {#if selected && selectedCode !== null}
      <strong>Layer {layer} · row {selected.row}, column {selected.col}</strong>
      <span class="muted">{legendOf(selectedCode).title}</span>
      {#if swapping}
        <span class="hint">Click the key it should trade places with.</span>
      {:else if capturing}
        <span class="hint">Press a key on your keyboard to assign it…</span>
      {/if}
    {:else}
      <span class="muted">Select a key above, then pick what it should do.</span>
    {/if}
  </div>
  <!-- The demo's keys are not real, but the hotkey would be. -->
  {#if profiles?.loaded && !controller.isDemo}
    {#key `${layer}/${selectedIndex}`}
      <ComputerKeyCard {controller} store={profiles} {plugins} {toasts} {layer} place={selected} />
    {/key}
  {/if}
  <KeycodePicker
    {codec}
    current={selectedCode}
    {layerCount}
    disabled={!selected}
    onpick={(code) => assign(code)}
  />
</div>

{#if native && definition && !controller.isDemo}
  <LayerOverlayCard {controller} {definition} backend={native} />
{/if}

<style>
  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    margin-bottom: 0.9rem;
  }

  .edits {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
    margin-left: auto;
  }

  .capture {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    color: var(--muted);
    font-size: 0.92rem;
    cursor: pointer;
  }

  small {
    opacity: 0.75;
  }

  .stage {
    margin-bottom: 1.25rem;
  }

  .hidden-keys {
    margin-top: 1.25rem;
    padding: 0.8rem 1.1rem;
  }

  .hidden-keys summary {
    cursor: pointer;
    font-weight: 600;
  }

  .hidden-keys p {
    margin: 0.5rem 0 0.75rem;
    font-size: 0.9rem;
  }

  .selection {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.4rem 0.8rem;
    margin: -1.15rem -1.3rem 1rem;
    padding: 0.85rem 1.3rem;
    border-bottom: 1px solid var(--border);
    border-radius: var(--radius) var(--radius) 0 0;
    background: var(--surface-2);
  }

  .hint {
    color: var(--accent);
    font-weight: 600;
  }
</style>
