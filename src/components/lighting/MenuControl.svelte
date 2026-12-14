<script lang="ts">
  import ColorControl from './ColorControl.svelte';
  import { controlBytes, controlNumber } from '$lib/definition/menu-values';
  import type { MenuControl } from '$lib/definition/menus';
  import { KeycodeParseError, type KeycodeCodec } from '$lib/keycodes/codec';

  interface Props {
    control: MenuControl;
    value: readonly number[] | undefined;
    unsupported?: boolean;
    codec?: KeycodeCodec | null;
    onchange: (bytes: number[]) => void;
  }

  let { control, value, unsupported = false, codec = null, onchange }: Props = $props();

  const inputId = $derived(`control-${control.id}`);
  const number = $derived(controlNumber(control, value));
  const disabled = $derived(unsupported || value === undefined);
  const display = $derived(
    control.min === 0 && control.max === 255
      ? `${Math.round((number / 255) * 100)}%`
      : String(number),
  );

  let keycodeText = $state('');
  let keycodeError = $state('');

  function setNumber(next: number) {
    onchange(controlBytes(control, next));
  }

  function applyKeycode(event: SubmitEvent) {
    event.preventDefault();
    if (!codec) return;
    keycodeError = '';
    try {
      setNumber(codec.parse(keycodeText));
      keycodeText = '';
    } catch (error) {
      keycodeError = error instanceof KeycodeParseError ? error.message : String(error);
    }
  }
</script>

<div class="control" class:unsupported>
  <label class="label" for={inputId}>{control.label}</label>

  <div class="input">
    {#if control.type === 'range'}
      <input
        id={inputId}
        type="range"
        min={control.min}
        max={control.max}
        step="1"
        value={number}
        {disabled}
        oninput={(event) => setNumber(event.currentTarget.valueAsNumber)}
      />
      <output for={inputId} class="value">{display}</output>
    {:else if control.type === 'dropdown'}
      <select
        id={inputId}
        value={number}
        {disabled}
        onchange={(event) => setNumber(Number(event.currentTarget.value))}
      >
        {#if !control.choices.some((choice) => choice.value === number)}
          <option value={number} disabled>Unknown ({number})</option>
        {/if}
        {#each control.choices as choice (choice.value)}
          <option value={choice.value}>{choice.label}</option>
        {/each}
      </select>
    {:else if control.type === 'toggle'}
      {@const on = control.choices[1]?.value ?? 1}
      {@const off = control.choices[0]?.value ?? 0}
      <label class="switch">
        <input
          id={inputId}
          type="checkbox"
          role="switch"
          checked={number === on}
          {disabled}
          onchange={(event) => setNumber(event.currentTarget.checked ? on : off)}
        />
        <span>{number === on ? 'On' : 'Off'}</span>
      </label>
    {:else if control.type === 'color'}
      <ColorControl
        id={inputId}
        label={control.label}
        hue={value?.[0] ?? 0}
        saturation={value?.[1] ?? 0}
        {disabled}
        onchange={(hue, saturation) => onchange([hue, saturation])}
      />
    {:else if control.type === 'button'}
      <button
        id={inputId}
        class="btn"
        {disabled}
        onclick={() => setNumber(control.choices[0]?.value ?? 1)}
      >
        {control.label}
      </button>
    {:else if control.type === 'keycode'}
      <form class="keycode" onsubmit={applyKeycode}>
        <code title={codec ? codec.describe(number).title : ''}>
          {codec ? codec.format(number) : number}
        </code>
        <input
          id={inputId}
          type="text"
          placeholder="e.g. KC_MUTE"
          bind:value={keycodeText}
          {disabled}
          spellcheck="false"
        />
        <button class="btn" type="submit" disabled={disabled || !keycodeText.trim()}>Set</button>
      </form>
      {#if keycodeError}<p class="error-text">{keycodeError}</p>{/if}
    {/if}
  </div>

  {#if unsupported}
    <p class="muted hint">Not available in this keyboard's firmware.</p>
  {/if}
</div>

<style>
  .control {
    display: grid;
    grid-template-columns: minmax(140px, 220px) 1fr;
    align-items: center;
    gap: 0.4rem 1.25rem;
  }

  .label {
    font-weight: 550;
  }

  .input {
    display: flex;
    align-items: center;
    gap: 0.9rem;
    min-width: 0;
  }

  .input select {
    min-width: 220px;
    max-width: 100%;
  }

  .value {
    min-width: 3.5rem;
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--muted);
  }

  .switch {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    cursor: pointer;
  }

  .keycode {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .hint {
    grid-column: 2;
    margin: 0;
    font-size: 0.85rem;
  }

  .unsupported .label {
    color: var(--muted);
  }

  @media (max-width: 640px) {
    .control {
      grid-template-columns: 1fr;
    }

    .hint {
      grid-column: 1;
    }
  }
</style>
