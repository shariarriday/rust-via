<script lang="ts">
  import RangeField from '../common/RangeField.svelte';
  import Toggle from '../common/Toggle.svelte';
  import type { AppStore } from '$lib/state/app.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';

  // What goes for every hotkey. Few people need it often, so it is folded away.
  interface Props {
    store: ProfilesStore;
    app: AppStore | null;
  }

  let { store, app }: Props = $props();
</script>

<details>
  <summary>Settings for every hotkey: tapping, holding and messages</summary>
  <div class="tap">
    <RangeField
      label="Held after"
      min={100}
      max={500}
      step={10}
      unit=" ms"
      bind:value={store.tapTime}
    />
  </div>
  <p class="muted small">
    One key can do up to three things: tapped, held and double-tapped, such as Caps Lock that is Esc
    when tapped and Ctrl when held. Such a key waits a moment to see which one it is.
  </p>
  <p class="muted small">
    Any key can also be held for another one, such as CAPS+T or SPACE+J. To record that, hold the
    first key while you press the second. By itself such a key types once you let go of it.
  </p>
  {#if app?.labels}
    <div class="labels">
      <Toggle
        label="Say on the screen what a hotkey did"
        on={app.labels.on}
        onturn={app.turnLabels}
      />
      <p class="muted small">
        For a moment, where nothing else shows it: “Sound: Headset”, “Volume 40%”, or why it did not
        work.
        {#if app.labels.takesFocus}
          Your desktop may take the keys away from the app you are using meanwhile, so this is off
          unless you want it.
        {/if}
      </p>
    </div>
  {/if}
</details>

<style>
  details {
    margin-top: 1rem;
  }

  summary {
    cursor: pointer;
  }

  .tap {
    max-width: 16rem;
    margin-top: 0.8rem;
  }

  .small {
    margin: 0.8rem 0 0;
    font-size: 0.85rem;
  }

  .labels {
    margin-top: 1rem;
  }

  .labels .small {
    margin: 0.2rem 0 0;
  }
</style>
