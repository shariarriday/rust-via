<script lang="ts">
  import type { LightingControls } from '$lib/lighting/preview';
  import { currentLighting, describeSettings, type Setting } from '$lib/profiles/model';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';

  interface Props {
    controller: KeyboardController;
    controls: LightingControls;
    store: ProfilesStore;
    toasts: ToastStore;
    /** The lights are off, so there is no look to save or change. */
    disabled: boolean;
  }

  let { controller, controls, store, toasts, disabled }: Props = $props();
  let name = $state('');
  const now = $derived(currentLighting(controls, controller.menuValues));
  const known = $derived(store.scenes.some((scene) => scene.name === name.trim()));

  async function attempt(change: Promise<void>): Promise<boolean> {
    try {
      await change;
      return true;
    } catch (error) {
      toasts.push('error', errorMessage(error));
      return false;
    }
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const lighting = $state.snapshot(now) as Setting[];
    if (await attempt(store.saveScene(name.trim(), lighting))) name = '';
  }

  /** Makes it the keyboard's own lighting, as if chosen above. */
  function use(lighting: readonly Setting[]) {
    for (const { command, value } of lighting) {
      const control = Object.values(controls).find((c) => c.command.join() === command.join());
      if (control) controller.setMenuValue(control, [...value]);
    }
  }
</script>

<section class="card" aria-label="Lighting scenes">
  <div class="card-head">
    <h2>Lighting scenes</h2>
    <p>
      Looks with a name. A hotkey with the action "Show a lighting scene" shows one in any app,
      until you press it again.
    </p>
  </div>
  {#if store.status?.scene}
    <p role="status">
      <strong>{store.status.scene}</strong> is shown while other windows are in front.
      <button class="btn btn-sm" onclick={() => attempt(store.endScene())}>End it</button>
    </p>
  {/if}
  {#each store.scenes as scene (scene.name)}
    <div class="scene">
      <input
        type="text"
        aria-label="Scene name"
        value={scene.name}
        onchange={async (event) => {
          const box = event.currentTarget;
          if (!(await attempt(store.renameScene(scene, box.value.trim())))) box.value = scene.name;
        }}
      />
      <span class="muted look">{describeSettings(scene.lighting, controls)}</span>
      <button
        class="btn btn-sm"
        aria-label="Use {scene.name}"
        title="Make it the keyboard's own lighting"
        {disabled}
        onclick={() => use(scene.lighting)}
      >
        Use
      </button>
      <button
        class="btn btn-ghost btn-sm"
        aria-label="Delete {scene.name}"
        onclick={() => attempt(store.removeScene(scene))}
      >
        Delete
      </button>
    </div>
  {/each}
  <form class="scene" onsubmit={save}>
    <input
      type="text"
      aria-label="Name of the scene"
      placeholder="e.g. Film night"
      bind:value={name}
    />
    <button class="btn btn-sm" type="submit" disabled={disabled || !name.trim() || !now.length}>
      {known ? 'Replace it with this look' : 'Save this look'}
    </button>
  </form>
</section>

<style>
  .card {
    margin-top: 1rem;
  }

  .scene {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.5rem;
    margin-top: 0.5rem;
  }

  .look {
    flex: 1 1 10rem;
    font-size: 0.88rem;
  }
</style>
