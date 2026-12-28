<script lang="ts">
  import { tick, untrack } from 'svelte';
  import type { KeycodeCodec } from '$lib/keycodes/codec';
  import { supportsMacroDelays } from '$lib/macros/buffer';
  import { formatMacroText, parseMacroText } from '$lib/macros/text';
  import type { MacroAction } from '$lib/macros/types';
  import { errorMessage } from '$lib/utils/async';

  interface Props {
    /** Macros as stored on the keyboard; the editor starts from these. */
    macros: readonly (readonly MacroAction[])[];
    count: number;
    codec: KeycodeCodec;
    protocolVersion: number;
    bufferSize: number;
    /** Encoded size in bytes of a set of macros. */
    measure: (macros: readonly (readonly MacroAction[])[]) => number;
    /** What was edited before and not saved, if anything. */
    draft: readonly string[] | null;
    /** Keeps the edits, so that they survive switching tabs. */
    ondraft: (draft: string[] | null) => void;
    onsave: (macros: MacroAction[][]) => Promise<boolean>;
    onclear: () => void;
  }

  let {
    macros,
    count,
    codec,
    protocolVersion,
    bufferSize,
    measure,
    draft,
    ondraft,
    onsave,
    onclear,
  }: Props = $props();

  const nameOf = (code: number) => codec.format(code);
  const resolve = (name: string) => codec.parse(name);

  const original = untrack(() =>
    Array.from({ length: count }, (_, i) => formatMacroText(macros[i] ?? [], nameOf)),
  );
  let texts = $state(untrack(() => [...(draft ?? original)]));
  let selected = $state(0);
  let saving = $state(false);
  let insertKey = $state('KC_ENT');
  let textarea = $state<HTMLTextAreaElement>();

  const delays = $derived(supportsMacroDelays(protocolVersion));
  const parsed = $derived(
    texts.map((text) => {
      try {
        return { actions: parseMacroText(text, resolve), error: null };
      } catch (error) {
        return { actions: [] as MacroAction[], error: errorMessage(error) };
      }
    }),
  );
  const errors = $derived(parsed.filter((entry) => entry.error !== null).length);
  const usage = $derived.by(() => {
    if (errors > 0) return { bytes: null, error: null };
    try {
      return { bytes: measure(parsed.map((entry) => entry.actions)), error: null };
    } catch (error) {
      return { bytes: null, error: errorMessage(error) };
    }
  });
  const overflow = $derived(usage.bytes !== null && usage.bytes > bufferSize);
  const dirty = $derived(texts.some((text, i) => text !== original[i]));
  $effect(() => ondraft(dirty ? [...texts] : null));
  const current = $derived(parsed[selected]);
  const basicKeys = $derived(
    (codec.categories().find((c) => c.id === 'basic')?.items ?? []).filter(
      (item) => item.code >= 0x04 && item.code <= 0xff,
    ),
  );

  async function insert(token: string) {
    const area = textarea;
    const text = texts[selected] ?? '';
    const start = area?.selectionStart ?? text.length;
    const end = area?.selectionEnd ?? text.length;
    texts[selected] = text.slice(0, start) + token + text.slice(end);
    await tick();
    area?.focus();
    area?.setSelectionRange(start + token.length, start + token.length);
  }

  async function save() {
    if (errors > 0 || overflow || usage.error) return;
    saving = true;
    try {
      await onsave(parsed.map((entry) => [...entry.actions]));
    } finally {
      saving = false;
    }
  }

  function revert() {
    texts = [...original];
  }
</script>

<p class="muted">
  The keyboard keeps these and types them by itself, also on other computers and without this app.
  Computer macros, in the Hotkeys tab, can do more, but only here while the app runs.
</p>
<div class="macros">
  <nav class="list card" aria-label="Keyboard macros">
    {#each texts as text, index (index)}
      <button
        class="macro"
        class:active={selected === index}
        class:invalid={parsed[index]?.error}
        aria-current={selected === index ? 'true' : undefined}
        onclick={() => (selected = index)}
      >
        <span class="id">M{index}</span>
        <span class="preview">{text ? text.slice(0, 28) : 'Empty'}</span>
        {#if text !== original[index]}<span class="dot" title="Unsaved changes"></span>{/if}
      </button>
    {/each}
  </nav>

  <div class="editor card">
    <div class="editor-head">
      <h2>Macro {selected}</h2>
      <span class="muted">
        Assign it with the <code>MC_{selected}</code> key on the Keymap tab.
      </span>
    </div>

    <label class="sr-only" for="macro-text">Macro {selected} text</label>
    <textarea
      id="macro-text"
      rows="6"
      spellcheck="false"
      bind:this={textarea}
      bind:value={texts[selected]}
      placeholder={'Type text, or keys like {KC_LCTL,KC_C}'}></textarea>
    {#if current?.error}<p class="error-text" role="alert">{current.error}</p>{/if}

    <div class="insert">
      <label>
        <span class="sr-only">Key to insert</span>
        <select bind:value={insertKey}>
          {#each basicKeys as item (item.code)}
            <option value={item.name}>{item.name} — {item.label}</option>
          {/each}
        </select>
      </label>
      <button class="btn" onclick={() => insert(`{${insertKey}}`)}>Insert key</button>
      {#if delays}
        <button class="btn" onclick={() => insert('{100}')}>Insert 100 ms delay</button>
      {/if}
    </div>

    <details class="syntax">
      <summary>Macro syntax</summary>
      <ul>
        <li><code>Hello</code> types text (ASCII only)</li>
        <li><code>{'{KC_ENT}'}</code> taps a key</li>
        <li><code>{'{KC_LCTL,KC_C}'}</code> presses keys together (chord)</li>
        <li><code>{'{+KC_LSFT}'}</code> / <code>{'{-KC_LSFT}'}</code> holds / releases a key</li>
        {#if delays}<li><code>{'{250}'}</code> waits 250 ms (up to 9999)</li>{/if}
        <li><code>\{'{'}</code> types a literal <code>{'{'}</code></li>
      </ul>
    </details>

    <div class="footer">
      <div class="meter" aria-live="polite">
        {#if usage.bytes !== null}
          <div class="bar" class:over={overflow}>
            <span style="width:{Math.min(100, (usage.bytes / Math.max(bufferSize, 1)) * 100)}%"
            ></span>
          </div>
          <span class:error-text={overflow}>{usage.bytes} / {bufferSize} bytes</span>
        {:else if usage.error}
          <span class="error-text">{usage.error}</span>
        {:else}
          <span class="error-text">{errors} macro{errors === 1 ? '' : 's'} with errors</span>
        {/if}
      </div>
      <div class="buttons">
        <button class="btn btn-danger" onclick={onclear}>Clear all</button>
        <button class="btn" onclick={revert} disabled={!dirty || saving}>Revert</button>
        <button
          class="btn btn-primary"
          onclick={save}
          disabled={!dirty || saving || errors > 0 || overflow || !!usage.error}
        >
          {saving ? 'Saving…' : 'Save macros'}
        </button>
      </div>
    </div>
  </div>
</div>

<style>
  .macros {
    display: grid;
    grid-template-columns: 240px 1fr;
    gap: 1rem;
    align-items: start;
  }

  .list {
    display: grid;
    gap: 2px;
    padding: 0.5rem;
    max-height: 560px;
    overflow-x: hidden;
    overflow-y: auto;
  }

  .macro {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 0.6rem;
    padding: 0.45rem 0.6rem;
    border: none;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .macro:hover {
    background: var(--surface-2);
  }

  .macro.active {
    background: var(--accent-soft);
  }

  .macro.invalid .id {
    color: var(--danger);
  }

  .id {
    font-weight: 700;
    min-width: 2.2rem;
  }

  .preview {
    flex: 1;
    min-width: 0;
    color: var(--muted);
    font-family: var(--mono);
    font-size: 0.8rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--warning);
  }

  .editor-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0.4rem 1rem;
    margin-bottom: 0.6rem;
  }

  .editor-head h2 {
    margin: 0;
  }

  textarea {
    width: 100%;
    min-height: 9rem;
  }

  .insert {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    margin: 0.75rem 0;
  }

  .insert select {
    max-width: 260px;
  }

  .syntax {
    font-size: 0.9rem;
  }

  .syntax summary {
    cursor: pointer;
    color: var(--muted);
  }

  .syntax ul {
    margin: 0.5rem 0 0;
    padding-left: 1.2rem;
  }

  .footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    margin-top: 1rem;
    padding-top: 1rem;
    border-top: 1px solid var(--border);
  }

  .meter {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    font-size: 0.88rem;
    color: var(--muted);
  }

  .bar {
    width: 160px;
    height: 8px;
    border-radius: 999px;
    background: var(--surface-3);
    overflow: hidden;
  }

  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
  }

  .bar.over span {
    background: var(--danger);
  }

  .buttons {
    display: flex;
    gap: 0.5rem;
  }

  @media (max-width: 760px) {
    .macros {
      grid-template-columns: 1fr;
    }

    .list {
      max-height: 220px;
    }
  }
</style>
