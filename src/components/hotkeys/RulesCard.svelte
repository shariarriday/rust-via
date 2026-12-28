<script lang="ts">
  import ActionFields from '../profiles/ActionFields.svelte';
  import AppField from '../profiles/AppField.svelte';
  import Icon from '../common/Icon.svelte';
  import { RULE_ACTIONS, type References } from '$lib/profiles/actions';
  import type { RuleTrigger } from '$lib/profiles/model';
  import { DAYS, newTrigger, toggleDay, TRIGGERS } from '$lib/profiles/rules';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';

  interface Props {
    store: ProfilesStore;
    /** What actions can refer to. */
    references: References;
  }

  let { store, references }: Props = $props();
</script>

<section class="card" aria-label="Automations">
  <div class="card-head">
    <h2><Icon name="play" /> Automations</h2>
    <p>
      What happens by itself, without a key. Nothing happens while profiles are paused, and a time
      that passes while the computer is off or asleep is left out.
    </p>
  </div>
  {#each store.rules as rule, index (index)}
    {@const { trigger } = rule}
    {@const name = `automation ${index + 1}`}
    <div class="rule" class:off={!rule.enabled} role="group" aria-label="Automation {index + 1}">
      <input type="checkbox" aria-label="Use {name}" bind:checked={rule.enabled} />
      <select
        aria-label="When"
        value={trigger.on}
        onchange={(event) =>
          (rule.trigger = newTrigger(event.currentTarget.value as RuleTrigger['on'], trigger))}
      >
        {#each TRIGGERS as { value, label } (value)}<option {value}>{label}</option>{/each}
      </select>
      {#if trigger.on === 'time'}
        <input type="time" aria-label="Time" bind:value={trigger.at} />
        <div class="chip-tabs" role="group" aria-label="Days">
          {#each DAYS as { value, label } (value)}
            {@const chosen = trigger.days.includes(value)}
            <button
              class="chip"
              class:active={chosen}
              aria-pressed={chosen}
              onclick={() => (trigger.days = toggleDay(trigger.days, value))}
            >
              {label}
            </button>
          {/each}
        </div>
      {:else if trigger.on === 'appFront' || trigger.on === 'appLeft'}
        <div class="app">
          <AppField
            bind:value={trigger.app}
            apps={references.apps}
            fills="program"
            recent={store.status?.recentApps}
            aria-label="App"
            placeholder="App, e.g. Zoom"
          />
        </div>
      {/if}
      <span class="muted">then</span>
      <ActionFields
        bind:action={rule.action}
        bind:value={rule.value}
        {references}
        actions={RULE_ACTIONS}
        explicit
      />
      <button
        class="btn btn-ghost btn-sm remove"
        aria-label="Remove {name}"
        onclick={() => store.rules.splice(index, 1)}
      >
        Remove
      </button>
    </div>
  {:else}
    <p class="muted">No automations yet.</p>
  {/each}
  <button class="btn btn-sm add" onclick={() => store.addRule()}>New automation</button>
  <p class="muted small">
    For several things at once, play a computer macro from the list below. This window does not
    count as an app in front. A call is when a program listens to the microphone for more than a
    moment.
  </p>
</section>

<style>
  .rule {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    padding: 0.6rem 0;
    border-bottom: 1px solid var(--border);
  }

  .off > :not([type='checkbox'], :focus-within) {
    opacity: 0.6;
  }

  .app {
    width: 13rem;
  }

  .remove {
    margin-left: auto;
  }

  .chip {
    padding: 0.25rem 0.55rem;
  }

  .add {
    margin-top: 0.8rem;
  }

  .small {
    margin: 0.8rem 0 0;
    font-size: 0.85rem;
  }
</style>
