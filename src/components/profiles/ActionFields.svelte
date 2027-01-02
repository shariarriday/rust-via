<script lang="ts">
  import AppField from './AppField.svelte';
  import BrightnessField from './BrightnessField.svelte';
  import VolumeField from './VolumeField.svelte';
  import {
    ACTIONS,
    choicesOf,
    firstValue,
    inGroups,
    splitTurn,
    splitVolume,
    TURNS,
    turns,
    type Choice,
    type References,
  } from '$lib/profiles/actions';
  import { goesOn } from '$lib/profiles/apps';
  import type { Action } from '$lib/profiles/model';

  // What to do, and with what: for hotkeys, automations and macros.
  interface Props {
    action: Action;
    value: string;
    /** What the value can refer to. */
    references: References;
    actions?: typeof ACTIONS;
    /**
     * Nobody will see how things are when it happens, so it has to say which way to turn
     * them: "Switch" could do the opposite.
     */
    explicit?: boolean;
  }

  let {
    action = $bindable(),
    value = $bindable(),
    references,
    actions = ACTIONS,
    explicit = false,
  }: Props = $props();

  const placeholder = $derived(ACTIONS.find((known) => known.value === action)?.placeholder);
  /** Only a hotkey has them all. Nothing else can be pressed again. */
  const ofKey = $derived(actions === ACTIONS);
  const AGAIN =
    "Pressed again, the key goes on to the app's next window, or minimises the only one.";
  /** Not every desktop lets it, and not every app's windows are known. */
  const tellsAgain = $derived(
    action === 'open' && ofKey && goesOn(references.apps?.all ?? [], value),
  );

  const choices = $derived(choicesOf(action, references, explicit));
  const turned = $derived(turns(action, value));
  const [name, turn] = $derived(
    turned ? splitTurn(value, choices?.map((choice) => choice.value) ?? []) : [value, '' as const],
  );

  const isGone = $derived(choices !== null && !choices.some(({ value }) => value === name));
  /** A device may come back, but without these there is nothing to do. */
  const needsOther = $derived(isGone && ['play', 'scene', 'profile'].includes(action));

  /** Values of one action mean nothing to another. */
  function setAction(next: Action) {
    action = next;
    value = firstValue(next, references, explicit);
  }

  /** Keeps the way to turn it, where the new one can be turned at all. */
  function setName(next: string) {
    value = turns(action, next) ? next + (turn || (explicit ? ' on' : '')) : next;
  }
</script>

{#snippet options(some: readonly Choice[])}
  {#each some as { value, label }, index (index)}<option {value}>{label}</option>{/each}
{/snippet}

<select
  aria-label="Action"
  value={action}
  onchange={(event) => setAction(event.currentTarget.value as Action)}
>
  {#each actions as { value, label } (value)}<option {value}>{label}</option>{/each}
</select>
{#if choices}
  <select
    class="grow"
    aria-label="Action value"
    aria-invalid={needsOther || undefined}
    value={name}
    onchange={(event) => setName(event.currentTarget.value)}
  >
    {#each inGroups(choices) as [group, some] (group)}
      {#if group}
        <optgroup label={group}>{@render options(some)}</optgroup>
      {:else}
        {@render options(some)}
      {/if}
    {/each}
    {#if isGone}
      <option value={name}>{name ? `${name} (missing)` : 'Nothing to choose yet'}</option>
    {/if}
  </select>
  {#if turned}
    <select
      aria-label="Which way"
      value={turn}
      onchange={(event) => (value = name + event.currentTarget.value)}
    >
      {#each TURNS as { value, label } (value)}
        {#if value || !explicit || !turn}<option {value}>{label}</option>{/if}
      {/each}
    </select>
  {/if}
{:else if action === 'volume'}
  <VolumeField
    bind:value
    {explicit}
    title={ofKey && /^[+-]/.test(splitVolume(value)[1])
      ? 'It goes on while the key is held.'
      : undefined}
  />
{:else if action === 'brightness'}
  <BrightnessField bind:value />
{:else if action === 'overlay'}
  <span class="grow muted">On screen, for as long as the key is held.</span>
{:else if action === 'nothing'}
  <span class="grow muted">No app gets the key.</span>
{:else if action === 'open'}
  <AppField
    bind:value
    apps={references.apps}
    fills="name"
    aria-label="Action value"
    {placeholder}
    title={tellsAgain ? AGAIN : undefined}
  />
{:else}
  <input type="text" class="grow" aria-label="Action value" {placeholder} bind:value />
{/if}

{#if tellsAgain && !value}
  <p class="hint muted">{AGAIN}</p>
{/if}

{#if action === 'text' && value === 'retype'}
  <p class="hint muted">
    For what you typed with the wrong keyboard layout: the word just before the cursor, or else the
    selected text. Press it again to go back. For this, the keys of the last word are remembered, in
    memory only.
  </p>
{:else if action === 'brightness'}
  <p class="hint muted">
    With several displays, it is that of the one with the window in front. Not every monitor lets it
    be set over the cable.
  </p>
{:else if action === 'talk' && value === 'push'}
  <p class="hint muted">
    You are heard until you press this key for the first time. After that the microphone is only on
    while you hold it, and stays off when the app has quit.
  </p>
{/if}

<style>
  .grow {
    flex: 1 1 7rem;
    min-width: 0;
  }

  .hint {
    flex-basis: 100%;
    margin: 0;
    order: 1;
    font-size: 0.85rem;
  }
</style>
