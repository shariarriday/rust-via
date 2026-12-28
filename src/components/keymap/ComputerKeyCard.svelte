<script lang="ts">
  import { tick } from 'svelte';
  import ActionFields from '../profiles/ActionFields.svelte';
  import type { LayoutKey } from '$lib/definition/types';
  import type { KeycodeCodec } from '$lib/keycodes/codec';
  import { computerKey, freeKey, hotkeysOn } from '$lib/profiles/computer-keys';
  import { tellAlone } from '$lib/profiles/check';
  import { aloneIn, describeHotkeys } from '$lib/profiles/hotkeys';
  import type { Binding } from '$lib/profiles/model';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';

  // Gives a key an action on the computer: the key sends F13 or the like, which gets a hotkey.
  interface Props {
    controller: KeyboardController;
    store: ProfilesStore;
    plugins: PluginsStore;
    toasts: ToastStore;
    layer: number;
    /** The selected key. */
    place: LayoutKey | null;
  }

  let { controller, store, plugins, toasts, layer, place }: Props = $props();
  let draft = $state<Binding | null>(null);
  let busy = $state(false);
  let problem = $state('');
  let section = $state<HTMLElement>();

  const codec = $derived(controller.codec as KeycodeCodec);
  const references = $derived(store.references(plugins.plugins));
  const code = $derived(place ? codeAt(place) : 0);
  /** The key it sends already, if it is one for the computer. */
  const own = $derived(computerKey(code, codec));
  const trigger = $derived(
    own ?? freeKey(controller.keymap, controller.macros, codec, store.triggers),
  );
  const hotkeys = $derived(own ? hotkeysOn(own, store.profiles) : []);
  const several = $derived(hotkeys.length > 1 || hotkeys.some(({ when }) => when !== 'press'));
  /** It is a hotkey of the profile for every app. */
  const alone = $derived(aloneIn(store.profiles));

  function codeAt({ row, col }: Pick<LayoutKey, 'row' | 'col'>, on = layer): number {
    return controller.keymap[on]?.[row]?.[col] ?? 0;
  }

  /** What had the focus is gone when the form opens or closes. */
  async function focusFirst() {
    await tick();
    section?.querySelector<HTMLElement>('select, button')?.focus();
  }

  function edit() {
    void store.loadComputer();
    const [now] = hotkeys;
    const fresh = { action: 'open', value: '', when: 'press' } as const;
    draft = { ...(now ? $state.snapshot(now) : fresh), trigger: trigger ?? '', enabled: true };
    void focusFirst();
  }

  function close() {
    draft = null;
    void focusFirst();
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (!draft || !place) return;
    const hotkey = $state.snapshot(draft);
    const keycode = codec.parse(`KC_${hotkey.trigger}`);
    // Another key may be selected, or the keyboard gone, before this is done.
    const at = { layer, row: place.row, col: place.col };
    const isNew = !own;
    const written = () => codeAt(at, at.layer) === keycode;
    busy = true;
    problem = '';
    try {
      // Before the key, which stays as it is when the hotkey is refused.
      await store.saveHotkey(hotkey);
      try {
        await controller.setKeys([{ ...at, keycode }]);
      } finally {
        // A hotkey without a key is of no use.
        if (isNew && !written()) await store.removeHotkey(hotkey);
      }
      // The keyboard refused, and the controller has said so.
      if (!written()) return;
      close();
      toasts.push('success', 'Saved. Try the key while another window is in front.');
    } catch (error) {
      problem = errorMessage(error);
    } finally {
      busy = false;
    }
  }
</script>

<section class="computer" aria-label="On the computer" bind:this={section}>
  {#if draft}
    <form onsubmit={save}>
      <ActionFields bind:action={draft.action} bind:value={draft.value} {references} />
      <button class="btn btn-primary btn-sm" type="submit" disabled={busy}>
        {own ? 'Save' : 'Put it on this key'}
      </button>
      <button class="btn btn-ghost btn-sm" type="button" onclick={close}> Cancel </button>
    </form>
    {#if problem}<p class="error-text" role="alert">{problem}</p>{/if}
    <p class="muted">
      The key sends {draft.trigger}, and this app does the rest. So it does nothing while the app is
      not running, while profiles are paused, or while this window is in front.
      {#if alone.length}It also does nothing in {tellAlone(alone)}.{/if}
    </p>
  {:else if several}
    <p class="muted">
      On the computer, this key has more than one use: {describeHotkeys(hotkeys, references, ', ')}.
      Change them in the Hotkeys tab.
    </p>
  {:else}
    <button class="btn btn-sm" disabled={!place || !trigger} onclick={edit}>
      {hotkeys.length ? 'Change what it does' : 'Do something on the computer'}
    </button>
    {#if place && !trigger}
      <p class="muted">
        All twelve keys that can do this, F13 to F24, are taken. To free one, take it off its key
        and remove its hotkey in the Hotkeys tab.
      </p>
    {:else}
      <p class="muted">
        Opens an app, plays a macro, changes the volume and more. Only works while this app is
        running.
      </p>
    {/if}
  {/if}
</section>

<style>
  .computer,
  form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem 0.8rem;
  }

  .computer {
    margin-bottom: 1rem;
    padding-bottom: 1rem;
    border-bottom: 1px solid var(--border);
  }

  form {
    flex: 1 1 100%;
    gap: 0.5rem;
  }

  p {
    margin: 0;
    font-size: 0.88rem;
  }
</style>
