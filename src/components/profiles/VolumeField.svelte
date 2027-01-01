<script lang="ts">
  import { splitVolume } from '$lib/profiles/actions';

  interface Props {
    /**
     * `30`, `+5`, `-5` or `mute`, which may say which way: `mute on`. With `app` before it, it
     * is about the app in front.
     */
    value: string;
    /** Leaves out what depends on how things are. */
    explicit?: boolean;
    title?: string;
  }

  let { value = $bindable(), explicit = false, title }: Props = $props();
  const [ofApp, level] = $derived(splitVolume(value));
  const mutes = $derived(level.startsWith('mute'));
  const kind = $derived(mutes ? level : /^[+-]/.test(level) ? level[0]! : '=');
  const amount = $derived(mutes ? '5' : level.replace(/^[+-]/, ''));

  function set(ofApp: boolean, kind: string, amount: string) {
    const level = kind.startsWith('mute') ? kind : `${kind === '=' ? '' : kind}${amount}`;
    value = (ofApp ? 'app ' : '') + level;
  }
</script>

<span class="volume">
  <select
    aria-label="Whose volume"
    value={ofApp ? 'app' : 'all'}
    onchange={(event) => set(event.currentTarget.value === 'app', kind, amount)}
  >
    <option value="all">Everything</option>
    <option value="app">The app in front</option>
  </select>
  <select
    aria-label="Action value"
    {title}
    value={kind}
    onchange={(event) => set(ofApp, event.currentTarget.value, amount)}
  >
    <option value="+">Louder by</option>
    <option value="-">Quieter by</option>
    <option value="=">Exactly</option>
    {#if !explicit}<option value="mute">Mute, or not</option>{/if}
    <option value="mute on">Mute</option>
    <option value="mute off">Unmute</option>
  </select>
  {#if !mutes}
    <input
      type="number"
      aria-label="Volume in percent"
      min="0"
      max="100"
      value={amount}
      oninput={(event) => set(ofApp, kind, event.currentTarget.value)}
    /> %
  {/if}
</span>

<style>
  .volume {
    display: flex;
    flex: 1 1 7rem;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  input {
    width: 4.5rem;
  }
</style>
