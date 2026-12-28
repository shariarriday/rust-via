<script lang="ts">
  import { untrack } from 'svelte';
  import FileButton from '../common/FileButton.svelte';
  import AppCard from './AppCard.svelte';
  import BackupCard from './BackupCard.svelte';
  import CheckCard from './CheckCard.svelte';
  import RestorePointsCard from './RestorePointsCard.svelte';
  import { Task } from './task.svelte';
  import type { Cause } from '$lib/backup/history';
  import { showsOwnLighting } from '$lib/backup/setup';
  import type { DefinitionRegistry } from '$lib/definition/registry';
  import type { Native } from '$lib/native';
  import type { AppStore } from '$lib/state/app.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ConfirmStore } from '$lib/state/confirm.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { RestorePointsStore } from '$lib/state/restore-points.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';
  import { readJsonFile } from '$lib/utils/files';
  import { formatHex } from '$lib/utils/hex';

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
  let definitions = $state.raw(untrack(() => registry.list()));

  const definition = $derived(controller.definition);
  const info = $derived(controller.info);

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
  const keepsCopies = $derived(restorePoints !== null && !controller.isDemo);

  /** Resets something on the keyboard, after keeping a copy where there are any. */
  const reset = (label: string, cause: Cause, change: () => Promise<void>) =>
    task.run(label, () => (restorePoints ? restorePoints.before(cause, change) : change()));

  async function chooseLayoutOption(group: number, choice: number) {
    const next = [...controller.layoutOptions];
    next[group] = choice;
    await task.run('Changing the layout', () => controller.setLayoutOptions(next));
  }

  async function addDefinition(file: File) {
    try {
      const json = await readJsonFile(file);
      const added = registry.add(json);
      definitions = registry.list();
      // The keyboard may be waiting for just this one.
      const waiting = controller.isWaitingFor(added);
      const next = waiting ? '' : ' Reconnect the keyboard to use it.';
      toasts.push('success', `Added the definition for ${added.name}.${next}`);
      if (waiting) await controller.provideDefinition(json);
    } catch (error) {
      toasts.push('error', `Could not load the definition: ${errorMessage(error)}`);
    }
  }

  function removeDefinition(vendorId: number, productId: number) {
    registry.remove(vendorId, productId);
    definitions = registry.list();
  }

  const wayBack = (lighting = true) =>
    keepsCopies
      ? `A copy of how it is now is kept under Restore points first${lighting ? '' : ', but without the lighting, because something else shows at the moment'}.`
      : 'Consider exporting a backup first.';

  async function resetKeymap() {
    const ok = await confirm.ask({
      title: 'Reset the keymap?',
      message: `Every layer goes back to the firmware default. Keyboard macros and lighting are kept. ${wayBack()}`,
      confirmLabel: 'Reset keymap',
      danger: true,
    });
    if (ok) {
      await reset('Reset keymap', 'keymap-reset', async () => {
        await controller.resetKeymap();
        toasts.push('success', 'Keymap reset to the default.');
      });
    }
  }

  async function factoryReset() {
    const lighting = await showsOwnLighting(context).catch(() => true);
    const ok = await confirm.ask({
      title: 'Factory reset?',
      message: `This erases the keymap, keyboard macros and lighting stored on the keyboard and restores the firmware defaults. ${wayBack(lighting)}`,
      confirmLabel: 'Factory reset',
      danger: true,
    });
    if (ok) {
      await reset('Factory reset', 'factory-reset', async () => {
        await controller.resetEeprom();
        toasts.push('success', 'The keyboard was reset to its defaults.');
      });
    }
  }
</script>

<div class="settings">
  {#if !controller.ready}
    <p class="card muted">
      No keyboard is connected, so its own settings are not shown here. Everything below stays on
      this computer.
    </p>
  {/if}

  {#if definition && info}
    <section class="card">
      <h2>Keyboard</h2>
      <dl class="facts">
        <dt>Name</dt>
        <dd>{definition.name}</dd>
        <dt>USB device</dt>
        <dd>{controller.productName}</dd>
        <dt>Vendor / product ID</dt>
        <dd><code>{formatHex(definition.vendorId)} / {formatHex(definition.productId)}</code></dd>
        <dt>VIA protocol</dt>
        <dd>{info.protocolVersion}</dd>
        {#if info.firmwareVersion !== null}
          <dt>Firmware version</dt>
          <dd><code>{formatHex(info.firmwareVersion, 8)}</code></dd>
        {/if}
        <dt>Layers</dt>
        <dd>{info.layerCount}</dd>
        <dt>Keyboard macros</dt>
        <dd>{info.macroCount} ({info.macroBufferSize} bytes)</dd>
        <dt>Definition</dt>
        <dd>{controller.definitionSource === 'user' ? 'Loaded by you' : 'Built in'}</dd>
      </dl>
      {#if definition.warnings.length > 0}
        <details class="warnings">
          <summary>Definition notes ({definition.warnings.length})</summary>
          <ul>
            {#each definition.warnings as warning, index (index)}<li>{warning}</li>{/each}
          </ul>
        </details>
      {/if}
    </section>

    {#if definition.layoutOptions.length > 0}
      <section class="card">
        <h2>Layout options</h2>
        <p class="muted">Tell the keyboard which physical layout variant you have.</p>
        {#each definition.layoutOptions as option, group (group)}
          <label class="option">
            <span>{option.label}</span>
            <select
              value={controller.layoutOptions[group] ?? 0}
              disabled={task.busy}
              onchange={(event) => chooseLayoutOption(group, Number(event.currentTarget.value))}
            >
              {#each option.choices as choice, index (index)}
                <option value={index}>{choice}</option>
              {/each}
            </select>
          </label>
        {/each}
      </section>
    {/if}
  {/if}

  {#if app}
    <AppCard {app} {task} />
    <CheckCard {app} {task} />
  {/if}
  {#if controller.ready || native}<BackupCard {context} {task} {locked} />{/if}
  {#if restorePoints}<RestorePointsCard store={restorePoints} {context} {task} {locked} />{/if}

  <section class="card">
    <h2>Keyboard definitions</h2>
    <p class="muted">
      The NUT65 definition is built in. Load a VIA definition JSON to support a firmware variant or
      another VIA keyboard; it is stored {native ? 'on this computer' : 'in this browser'}.
    </p>
    <ul class="definitions">
      {#each definitions as entry (`${entry.source}-${entry.definition.vendorId}-${entry.definition.productId}`)}
        <li>
          <span>
            <strong>{entry.definition.name}</strong>
            <code class="muted">
              {formatHex(entry.definition.vendorId)}:{formatHex(entry.definition.productId)}
            </code>
            <span class="tag">{entry.source === 'user' ? 'Custom' : 'Built in'}</span>
          </span>
          {#if entry.source === 'user'}
            <button
              class="btn btn-ghost"
              onclick={() =>
                removeDefinition(entry.definition.vendorId, entry.definition.productId)}
            >
              Remove
            </button>
          {/if}
        </li>
      {/each}
    </ul>
    <FileButton onfile={addDefinition} label="VIA definition file">Load VIA definition…</FileButton>
  </section>

  {#if definition && info}
    <section class="card danger">
      <h2>Danger zone</h2>
      <div class="danger-row">
        <div>
          <strong>Reset keymap</strong>
          <p class="muted">Restore the firmware's default keymap on every layer.</p>
        </div>
        <button class="btn btn-danger" onclick={resetKeymap} disabled={task.busy}>
          Reset keymap
        </button>
      </div>
      <div class="danger-row">
        <div>
          <strong>Factory reset</strong>
          <p class="muted">
            {#if locked}
              The lights are off. Turn them back on first.
            {:else}
              Erase everything VIA stores on the keyboard. Only works if the firmware allows it.
            {/if}
          </p>
        </div>
        <button class="btn btn-danger" onclick={factoryReset} disabled={task.busy || locked}>
          Factory reset
        </button>
      </div>
      <p class="muted small">
        To flash new firmware, assign <code>QK_BOOT</code> (Special → Boot) to a key and press it to enter
        the bootloader.
      </p>
    </section>
  {/if}
</div>

<style>
  .settings {
    display: grid;
    gap: 1rem;
  }

  .settings > :global(.card + .card) {
    margin-top: 0;
  }

  .settings > p {
    margin: 0;
  }

  .facts {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 0.35rem 1.5rem;
    margin: 0;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
  }

  .warnings {
    margin-top: 0.9rem;
    font-size: 0.9rem;
  }

  .warnings summary {
    cursor: pointer;
    color: var(--muted);
  }

  .option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    max-width: 520px;
    margin-top: 0.5rem;
  }

  .definitions {
    list-style: none;
    padding: 0;
    margin: 0 0 0.9rem;
    display: grid;
    gap: 0.4rem;
  }

  .definitions li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.45rem 0.7rem;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }

  .definitions span {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem;
  }

  .tag {
    font-size: 0.75rem;
    padding: 0.05rem 0.5rem;
    border-radius: 999px;
    background: var(--surface-3);
  }

  .danger {
    border-color: color-mix(in srgb, var(--danger) 40%, var(--border));
  }

  .danger-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.6rem 0;
    border-bottom: 1px solid var(--border);
  }

  .danger-row p {
    margin: 0;
    font-size: 0.9rem;
  }

  .small {
    font-size: 0.85rem;
    margin: 0.9rem 0 0;
  }
</style>
