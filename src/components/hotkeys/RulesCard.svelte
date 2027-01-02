<script lang="ts">
  import ActionFields from '../profiles/ActionFields.svelte';
  import AppField from '../profiles/AppField.svelte';
  import Icon from '../common/Icon.svelte';
  import EntryLine from './EntryLine.svelte';
  import { CARDS } from './OnThisTab.svelte';
  import { RULE_ACTIONS, type References } from '$lib/profiles/actions';
  import { short } from '$lib/profiles/check';
  import { readHotkey } from '$lib/profiles/hotkeys';
  import type { Rule, RuleTrigger } from '$lib/profiles/model';
  import { DAYS, describeTrigger, newTrigger, toggleDay, TRIGGERS } from '$lib/profiles/rules';
  import { deleteAndOffer } from '$lib/state/delete';
  import { goThroughLines, type Folds } from '$lib/state/folds.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  interface Props {
    store: ProfilesStore;
    folds: Folds<Rule>;
    /** What actions can refer to. */
    references: References;
    toasts: ToastStore;
  }

  let { store, folds, references, toasts }: Props = $props();

  /** It is described like a hotkey, only that nobody presses anything. */
  const doing = (rule: Rule) =>
    readHotkey({ ...rule, trigger: '', when: 'press' }, references).what;

  const remove = (rule: Rule, index: number) => () =>
    deleteAndOffer(store, toasts, {
      said: `Deleted the automation “${describeTrigger(rule.trigger)}”.`,
      change: () => store.rules.splice(index, 1),
      show: () => folds.goTo(store.rules[index]),
    });
</script>

<section class="card" aria-label="Automations" data-starts-itself>
  <div class="card-head">
    <h2 id={CARDS.automations} tabindex="-1"><Icon name="play" /> Automations</h2>
    <p>
      What happens by itself, without a key. Nothing happens while profiles are paused, and a time
      that passes while the computer is off or asleep is left out.
    </p>
  </div>
  {#snippet editor(rule: Rule, index: number)}
    {@const { trigger } = rule}
    <div class="rule">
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
        aria-label="Remove automation {index + 1}"
        onclick={() => void folds.remove(rule, remove(rule, index))}
      >
        Remove
      </button>
    </div>
  {/snippet}
  {#if store.rules.length}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <ul aria-label="Your automations" onkeydown={goThroughLines}>
      {#each store.rules as rule, index (rule)}
        <EntryLine
          entry={rule}
          {folds}
          name="automation {index + 1}"
          matter={store.matters.of(rule)}
          bind:enabled={rule.enabled}
        >
          {#snippet line()}
            <span>{describeTrigger(rule.trigger)}:</span> <span>{short(doing(rule))}</span>
          {/snippet}
          {#snippet form()}{@render editor(rule, index)}{/snippet}
        </EntryLine>
      {/each}
    </ul>
  {:else}
    <p class="muted">No automations yet.</p>
  {/if}
  <button
    class="btn btn-sm add"
    {@attach folds.endAt}
    onclick={() => void folds.enter(store.addRule())}
  >
    New automation
  </button>
  <p class="muted small">
    For several things at once, play a computer macro from the list below. This window does not
    count as an app in front. A call is when a program listens to the microphone for more than a
    moment.
  </p>
</section>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rule {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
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
