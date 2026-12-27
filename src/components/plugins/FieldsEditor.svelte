<script lang="ts">
  import type { EditorProps } from './editors';
  import RangeField from '../common/RangeField.svelte';

  // For plugins that describe their settings: a form made from the description.
  let { draft, plugin }: EditorProps = $props();
  const texts = $derived(draft.settings as Record<string, string>);
  const numbers = $derived(draft.settings as Record<string, number>);
  const switches = $derived(draft.settings as Record<string, boolean>);
</script>

<div class="fields">
  {#each plugin.fields as field (field.key)}
    {#if field.type === 'number'}
      <RangeField
        label={field.label}
        min={field.min}
        max={field.max}
        step={field.step}
        unit={field.unit}
        bind:value={numbers[field.key]!}
      />
    {:else if field.type === 'switch'}
      <label class="check">
        <input type="checkbox" bind:checked={switches[field.key]} />
        {field.label}
      </label>
    {:else if field.type === 'color'}
      <label class="check">
        <input type="color" bind:value={texts[field.key]} />
        {field.label}
      </label>
    {:else if field.type === 'choice'}
      <label>
        <span class="label">{field.label}</span>
        <select bind:value={texts[field.key]}>
          {#each field.choices as choice (choice.value)}
            <option value={choice.value}>{choice.label}</option>
          {/each}
        </select>
      </label>
    {:else}
      <label>
        <span class="label">{field.label}</span>
        <input type="text" bind:value={texts[field.key]} />
      </label>
    {/if}
  {/each}
</div>

<style>
  input[type='text'] {
    width: 100%;
  }
</style>
