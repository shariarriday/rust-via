<script lang="ts">
  import FileButton from '../common/FileButton.svelte';
  import RestorePoints from './RestorePoints.svelte';
  import { askAndRestore, type RestoreContext } from './restore';
  import type { Task } from './task.svelte';
  import { collectSetup } from '$lib/backup/setup';
  import type { RestorePointsStore } from '$lib/state/restore-points.svelte';
  import { backupFilename, downloadJson, readJsonFile } from '$lib/utils/files';

  interface Props {
    context: RestoreContext;
    task: Task;
    /** Every light is off, and the keyboard with it cannot tell its own lighting. */
    locked: boolean;
    restorePoints: RestorePointsStore | null;
  }

  let { context, task, locked, restorePoints }: Props = $props();
  const { controller, native, toasts } = $derived(context);

  const save = () =>
    task.run('Export', async () => {
      const setup = await collectSetup(context);
      downloadJson(backupFilename(setup.name ?? 'rust-via'), setup);
      if (controller.ready && !setup.customValues) {
        toasts.push(
          'info',
          "The backup has no lighting: a profile or a live light shows, not the keyboard's own.",
        );
      }
      if (controller.macroMemory.count && !setup.macros) {
        toasts.push(
          'info',
          'The backup has no keyboard macros: writing them was cut off, so some may be half of what they were.',
        );
      }
    });

  const restore = (file: File) =>
    task.run('Restore', async () =>
      askAndRestore(await readJsonFile(file), `the contents of “${file.name}”`, context),
    );
</script>

<section class="card" aria-label="Backup">
  <h2>Backup</h2>
  <p class="muted">
    {#if controller.ready}
      Save the keymap, keyboard macros and lighting to a file{native
        ? ', with your profiles, hotkeys and live lights,'
        : ''} or restore them from one. Backups use QMK keycode names, so they stay readable.
    {:else}
      Save your profiles, hotkeys and live lights to a file, or restore them from one. With a
      keyboard connected, a backup holds its keymap, keyboard macros and lighting too.
    {/if}
  </p>
  {#if locked}
    <p role="status">
      The lights are off, so the keyboard cannot tell its own lighting. Turn them back on to save or
      restore a backup.
    </p>
  {/if}
  <div class="row">
    <button class="btn btn-primary" onclick={save} disabled={task.busy || locked}>
      Export backup
    </button>
    <FileButton onfile={restore} disabled={task.busy || locked} label="Restore backup file">
      Restore backup…
    </FileButton>
  </div>
  {#if restorePoints}<RestorePoints store={restorePoints} {context} {task} {locked} />{/if}
</section>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
</style>
