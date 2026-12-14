<script lang="ts">
  import Icon from '../common/Icon.svelte';
  import type { LightBarInfo } from '$lib/device/extras';

  interface Props {
    info: LightBarInfo;
  }

  let { info }: Props = $props();
</script>

<section class="card" aria-labelledby="light-bar-title">
  <div class="card-head">
    <h2 id="light-bar-title"><Icon name="bar" /> Light bar</h2>
    <p>
      The light bar is set on the keyboard itself: its firmware does not expose the bar over VIA, so
      neither VIA nor this app can change its colour.
    </p>
  </div>

  <ul class="shortcuts">
    {#each info.shortcuts as shortcut (shortcut.action)}
      <li>
        <span class="combo">
          {#each shortcut.keys as key, index (key)}
            {#if index > 0}<span class="plus" aria-hidden="true">+</span>{/if}
            <kbd class="key">{key}</kbd>
          {/each}
        </span>
        <span>{shortcut.action}</span>
      </li>
    {/each}
  </ul>

  <p class="muted note">
    These work with the stock keymap. To put them on any key, open <strong>Keymap</strong>, pick a
    key, and choose
    {#each info.keycodes as name, index (name)}{#if index > 0}{index === info.keycodes.length - 1
          ? ' or '
          : ', '}{/if}<em>{name}</em>{/each}
    in the keyboard's own keycode group.
  </p>
</section>

<style>
  .shortcuts {
    display: grid;
    gap: 0.55rem;
    margin: 0 0 1rem;
    padding: 0;
    list-style: none;
  }

  .shortcuts li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.9rem;
  }

  .combo {
    display: inline-flex;
    align-items: center;
    gap: 0.3rem;
    min-width: 9.5rem;
  }

  .plus {
    color: var(--muted);
    font-size: 0.85rem;
  }

  .note {
    margin: 0;
    font-size: 0.88rem;
  }
</style>
