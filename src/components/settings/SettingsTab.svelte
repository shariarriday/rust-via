<script lang="ts">
  import { untrack } from 'svelte';
  import AppCard from './AppCard.svelte';
  import BackupCard from './BackupCard.svelte';
  import CheckCard from './CheckCard.svelte';
  import KeyboardCard from './KeyboardCard.svelte';
  import { Task } from './task.svelte';
  import type { DefinitionRegistry } from '$lib/definition/registry';
  import type { Native } from '$lib/native';
  import type { AppStore } from '$lib/state/app.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ConfirmStore } from '$lib/state/confirm.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { RestorePointsStore } from '$lib/state/restore-points.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';

  // What people come for goes first: the app itself, then the way back after a mistake, then
  // help, and last what is about the keyboard alone.
  interface Props {
    controller: KeyboardController;
    toasts: ToastStore;
    confirm: ConfirmStore;
    registry: DefinitionRegistry;
    /** The desktop app's core, whose settings go into backups too. */
    native?: Native | null;
    app?: AppStore | null;
    profiles?: ProfilesStore | null;
    plugins?: PluginsStore | null;
    /** Copies of the setup, which only the desktop app keeps. */
    restorePoints?: RestorePointsStore | null;
  }

  let {
    controller,
    toasts,
    confirm,
    registry,
    native = null,
    app = null,
    profiles = null,
    plugins = null,
    restorePoints = null,
  }: Props = $props();

  const task = untrack(() => new Task(toasts));
  const context = $derived({
    controller,
    native,
    profiles,
    plugins,
    restorePoints,
    toasts,
    confirm,
  });
  /** The keyboard tells effect 0 as its lighting then, and saving would save that along. */
  const locked = $derived(controller.ready && (plugins?.lights.off ?? false));
</script>

<div class="settings">
  {#if app}<AppCard {app} {task} />{/if}
  {#if controller.ready || native}
    <BackupCard {context} {task} {locked} {restorePoints} />
  {/if}
  {#if app}<CheckCard {app} {task} />{/if}
  <KeyboardCard {context} {registry} {task} {restorePoints} {locked} />
</div>

<style>
  .settings {
    display: grid;
    gap: 1rem;
  }

  .settings > :global(.card + .card) {
    margin-top: 0;
  }
</style>
