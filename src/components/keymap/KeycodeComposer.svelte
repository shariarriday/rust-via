<script lang="ts">
  import { untrack } from 'svelte';
  import { KeycodeParseError, type KeycodeCodec } from '$lib/keycodes/codec';
  import { MOD_ALT, MOD_CTRL, MOD_GUI, MOD_RIGHT, MOD_SHIFT } from '$lib/keycodes/modifiers';
  import type { KeycodeStructure } from '$lib/keycodes/scheme';
  import { errorMessage } from '$lib/utils/async';

  interface Props {
    codec: KeycodeCodec;
    current: number | null;
    layerCount: number;
    disabled?: boolean;
    onpick: (code: number) => void;
  }

  let { codec, current, layerCount, disabled = false, onpick }: Props = $props();

  type BuildKind = 'mods' | 'modTap' | 'layerTap' | 'oneShotMod' | 'layerMod';

  const KINDS: { id: BuildKind; label: string; help: string }[] = [
    {
      id: 'mods',
      label: 'Modifier + key',
      help: 'Sends the key with the modifiers held, e.g. Ctrl+C.',
    },
    { id: 'modTap', label: 'Mod-tap', help: 'Tap for the key, hold for the modifiers.' },
    { id: 'layerTap', label: 'Layer-tap', help: 'Tap for the key, hold to use the layer.' },
    {
      id: 'oneShotMod',
      label: 'One-shot modifier',
      help: 'Modifiers apply to the next key press.',
    },
    { id: 'layerMod', label: 'Layer + modifiers', help: 'Hold to use the layer with modifiers.' },
  ];

  const MOD_BITS = [
    { bit: MOD_CTRL, label: 'Ctrl' },
    { bit: MOD_SHIFT, label: 'Shift' },
    { bit: MOD_ALT, label: 'Alt' },
    { bit: MOD_GUI, label: 'GUI / Win / Cmd' },
  ];

  // Start from the selected key's keycode where it fits the builder. The parent
  // re-creates this component when the selection changes, so reading the
  // initial value once is intended.
  const start = untrack(() => ({
    structure: current === null ? null : codec.decode(current),
    text: current === null ? '' : codec.format(current),
  }));
  const initial: KeycodeStructure | null = start.structure;
  const initialMods = initial && 'mods' in initial ? initial.mods : MOD_CTRL;
  const initialKey = initial && 'key' in initial ? initial.key : 0x04;
  const initialLayer = initial && 'layer' in initial ? initial.layer : 1;

  let expression = $state(start.text);
  let expressionError = $state('');

  let kind = $state<BuildKind>(
    initial && KINDS.some((k) => k.id === initial.type) ? (initial.type as BuildKind) : 'mods',
  );
  let mods = $state(initialMods & ~MOD_RIGHT);
  let rightHand = $state((initialMods & MOD_RIGHT) !== 0);
  let key = $state(initialKey);
  let layer = $state(initialLayer);

  const basicKeys = $derived(
    (codec.categories().find((c) => c.id === 'basic')?.items ?? []).filter(
      (item) => item.code >= 0x04 && item.code <= 0xff,
    ),
  );
  const needsKey = $derived(kind === 'mods' || kind === 'modTap' || kind === 'layerTap');
  const needsMods = $derived(kind !== 'layerTap');
  const needsLayer = $derived(kind === 'layerTap' || kind === 'layerMod');

  const built = $derived.by((): { code: number } | { error: string } => {
    const fullMods = mods | (rightHand ? MOD_RIGHT : 0);
    if (needsMods && mods === 0) return { error: 'Choose at least one modifier.' };
    let structure: KeycodeStructure;
    switch (kind) {
      case 'mods':
      case 'modTap':
        structure = { type: kind, mods: fullMods, key };
        break;
      case 'layerTap':
        structure = { type: 'layerTap', layer, key };
        break;
      case 'oneShotMod':
        structure = { type: 'oneShotMod', mods: fullMods };
        break;
      case 'layerMod':
        structure = { type: 'layerMod', layer, mods: fullMods };
        break;
    }
    try {
      return { code: codec.encode(structure) };
    } catch (error) {
      return { error: errorMessage(error) };
    }
  });

  function toggleMod(bit: number, on: boolean) {
    mods = on ? mods | bit : mods & ~bit;
  }

  function applyExpression(event: SubmitEvent) {
    event.preventDefault();
    expressionError = '';
    try {
      onpick(codec.parse(expression));
    } catch (error) {
      expressionError =
        error instanceof KeycodeParseError
          ? error.message
          : `Invalid keycode: ${errorMessage(error)}`;
    }
  }
</script>

<div class="composer">
  <section>
    <h3>Build a keycode</h3>
    <div class="chip-tabs" role="group" aria-label="Keycode type">
      {#each KINDS as k (k.id)}
        <button
          class="chip"
          class:active={kind === k.id}
          aria-pressed={kind === k.id}
          onclick={() => (kind = k.id)}
        >
          {k.label}
        </button>
      {/each}
    </div>
    <p class="muted help">{KINDS.find((k) => k.id === kind)?.help}</p>

    <div class="fields">
      {#if needsMods}
        <fieldset>
          <legend>Modifiers</legend>
          {#each MOD_BITS as m (m.bit)}
            <label class="check">
              <input
                type="checkbox"
                checked={(mods & m.bit) !== 0}
                onchange={(event) => toggleMod(m.bit, event.currentTarget.checked)}
              />
              {m.label}
            </label>
          {/each}
          <label class="check">
            <input type="checkbox" bind:checked={rightHand} />
            Right-hand
          </label>
        </fieldset>
      {/if}

      {#if needsLayer}
        <label class="field">
          <span>Layer</span>
          <select bind:value={layer}>
            {#each { length: Math.max(layerCount, 1) }, index (index)}
              <option value={index}>Layer {index}</option>
            {/each}
          </select>
        </label>
      {/if}

      {#if needsKey}
        <label class="field">
          <span>Key</span>
          <select bind:value={key}>
            {#each basicKeys as item (item.code)}
              <option value={item.code}>{item.name} — {item.label}</option>
            {/each}
          </select>
        </label>
      {/if}
    </div>

    <div class="result">
      {#if 'code' in built}
        <code>{codec.format(built.code)}</code>
        <span class="muted">{codec.describe(built.code).title}</span>
        <button
          class="btn btn-primary"
          {disabled}
          onclick={() => 'code' in built && onpick(built.code)}
        >
          Assign
        </button>
      {:else}
        <span class="error-text">{built.error}</span>
      {/if}
    </div>
  </section>

  <section>
    <h3>Any keycode</h3>
    <p class="muted help">
      Type a QMK keycode such as <code>KC_MUTE</code>, <code>LCTL(KC_C)</code>,
      <code>LT(1,KC_SPC)</code>, <code>TD(0)</code> or a raw value like <code>0x7C00</code>.
    </p>
    <form class="expression" onsubmit={applyExpression}>
      <input
        type="text"
        bind:value={expression}
        aria-label="Keycode expression"
        spellcheck="false"
        autocomplete="off"
      />
      <button class="btn" type="submit" {disabled}>Assign</button>
    </form>
    {#if expressionError}<p class="error-text" role="alert">{expressionError}</p>{/if}
  </section>
</div>

<style>
  .composer {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(320px, 1fr));
    gap: 1.5rem;
  }

  .help {
    font-size: 0.88rem;
    margin: 0.5rem 0 0.75rem;
  }

  .fields {
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    align-items: flex-start;
  }

  fieldset {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 0.5rem 0.75rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 0.9rem;
    margin: 0;
  }

  legend {
    font-size: 0.82rem;
    color: var(--muted);
    padding: 0 0.25rem;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.92rem;
  }

  .field {
    display: grid;
    gap: 0.25rem;
    font-size: 0.85rem;
    color: var(--muted);
  }

  .result {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 0.9rem;
    margin-top: 1rem;
  }

  .expression {
    display: flex;
    gap: 0.5rem;
  }

  .expression input {
    flex: 1;
    font-family: var(--mono);
  }
</style>
