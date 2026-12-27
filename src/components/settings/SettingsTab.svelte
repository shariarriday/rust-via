<script lang="ts">
  import { untrack } from 'svelte';
  import type { DefinitionRegistry } from '$lib/definition/registry';
  import {
    collectDesktop,
    programsIn,
    readDesktop,
    restoreDesktop,
    type DesktopBackup,
  } from '$lib/backup/desktop';
  import type { Native } from '$lib/native';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ProfilesStore } from '$lib/state/profiles.svelte';
  import type { ConfirmStore } from '$lib/state/confirm.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { UnsupportedCommandError } from '$lib/hid/errors';
  import { errorMessage } from '$lib/utils/async';
  import { backupFilename, downloadJson, readJsonFile } from '$lib/utils/files';
  import { formatHex } from '$lib/utils/hex';

  interface Props {
    controller: KeyboardController;
    toasts: ToastStore;
    confirm: ConfirmStore;
    registry: DefinitionRegistry;
    /** The desktop app's core, whose settings go into backups too. */
    native?: Native | null;
    profiles?: ProfilesStore | null;
    plugins?: PluginsStore | null;
  }

  let {
    controller,
    toasts,
    confirm,
    registry,
    native = null,
    profiles = null,
    plugins = null,
  }: Props = $props();

  let busy = $state(false);
  let definitions = $state.raw(untrack(() => registry.list()));

  const definition = $derived(controller.definition);
  const info = $derived(controller.info);

  async function run(label: string, task: () => Promise<void>) {
    busy = true;
    try {
      await task();
    } catch (error) {
      const message =
        error instanceof UnsupportedCommandError
          ? 'the keyboard firmware does not support this.'
          : errorMessage(error);
      toasts.push('error', `${label} failed: ${message}`);
    } finally {
      busy = false;
    }
  }

  async function exportBackup() {
    if (!definition) return;
    try {
      const desktop = native && { desktop: await collectDesktop(native) };
      downloadJson(backupFilename(definition.name), { ...controller.exportBackup(), ...desktop });
    } catch (error) {
      toasts.push('error', `Export failed: ${errorMessage(error)}`);
    }
  }

  /** What restoring replaces, for the user to agree to. */
  function describeRestore(file: string, desktop: DesktopBackup | null): string {
    const what = desktop
      ? 'The keymap, macros and lighting on the keyboard, and the profiles, hotkeys and plugin settings on this computer,'
      : 'The keymap, macros and lighting on the keyboard';
    const programs = desktop ? programsIn(desktop) : [];
    const starts = programs.length ? ` Its hotkeys can start: ${programs.join(', ')}.` : '';
    return `${what} will be replaced with the contents of “${file}”.${starts}`;
  }

  async function restore(json: unknown, desktop: DesktopBackup | null) {
    const warnings = await controller.importBackup(json);
    if (native && desktop) {
      warnings.push(...(await restoreDesktop(native, desktop)));
      await Promise.all([profiles?.reload(), plugins?.refresh()]);
    }
    toasts.push('success', 'Backup restored.');
    for (const warning of warnings) toasts.push('info', warning);
  }

  async function importBackup(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    await run('Restore', async () => {
      const json = await readJsonFile(file);
      const desktop = native && readDesktop(json);
      const ok = await confirm.ask({
        title: 'Restore this backup?',
        message: describeRestore(file.name, desktop),
        confirmLabel: 'Restore',
      });
      if (ok) await restore(json, desktop);
    });
  }

  async function chooseLayoutOption(group: number, choice: number) {
    const next = [...controller.layoutOptions];
    next[group] = choice;
    await run('Changing the layout', () => controller.setLayoutOptions(next));
  }

  async function addDefinition(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    try {
      const added = registry.add(await readJsonFile(file));
      definitions = registry.list();
      toasts.push(
        'success',
        `Added the definition for ${added.name}. Reconnect the keyboard to use it.`,
      );
    } catch (error) {
      toasts.push('error', `Could not load the definition: ${errorMessage(error)}`);
    }
  }

  function removeDefinition(vendorId: number, productId: number) {
    registry.remove(vendorId, productId);
    definitions = registry.list();
  }

  async function resetKeymap() {
    const ok = await confirm.ask({
      title: 'Reset the keymap?',
      message: 'Every layer goes back to the firmware default. Macros and lighting are kept.',
      confirmLabel: 'Reset keymap',
      danger: true,
    });
    if (ok) {
      await run('Reset keymap', async () => {
        await controller.resetKeymap();
        toasts.push('success', 'Keymap reset to the default.');
      });
    }
  }

  async function factoryReset() {
    const ok = await confirm.ask({
      title: 'Factory reset?',
      message:
        'This erases the keymap, macros and lighting stored on the keyboard and restores the firmware defaults. Consider exporting a backup first.',
      confirmLabel: 'Factory reset',
      danger: true,
    });
    if (ok) {
      await run('Factory reset', async () => {
        await controller.resetEeprom();
        toasts.push('success', 'The keyboard was reset to its defaults.');
      });
    }
  }
</script>

<div class="settings">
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
        <dt>Macros</dt>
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

    <section class="card">
      <h2>Backup</h2>
      <p class="muted">
        Save the keymap, macros and lighting to a file{native
          ? ', with your profiles, hotkeys and plugin settings,'
          : ''} or restore them from one. Backups use QMK keycode names, so they stay readable.
      </p>
      <div class="row">
        <button class="btn btn-primary" onclick={exportBackup} disabled={busy}>
          Export backup
        </button>
        <label class="btn file-button" class:disabled={busy}>
          Restore backup…
          <input
            type="file"
            accept=".json,application/json"
            onchange={importBackup}
            disabled={busy}
            aria-label="Restore backup file"
          />
        </label>
      </div>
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
              disabled={busy}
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

  <section class="card">
    <h2>Keyboard definitions</h2>
    <p class="muted">
      The NUT65 definition is built in. Load a VIA definition JSON to support a firmware variant or
      another VIA keyboard; it is stored in this browser.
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
    <label class="btn file-button">
      Load VIA definition…
      <input
        type="file"
        accept=".json,application/json"
        onchange={addDefinition}
        aria-label="VIA definition file"
      />
    </label>
  </section>

  {#if definition && info}
    <section class="card danger">
      <h2>Danger zone</h2>
      <div class="danger-row">
        <div>
          <strong>Reset keymap</strong>
          <p class="muted">Restore the firmware's default keymap on every layer.</p>
        </div>
        <button class="btn btn-danger" onclick={resetKeymap} disabled={busy}>Reset keymap</button>
      </div>
      <div class="danger-row">
        <div>
          <strong>Factory reset</strong>
          <p class="muted">
            Erase everything VIA stores on the keyboard. Only works if the firmware allows it.
          </p>
        </div>
        <button class="btn btn-danger" onclick={factoryReset} disabled={busy}>Factory reset</button>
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

  .settings .card + .card {
    margin-top: 0;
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

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }

  .file-button {
    position: relative;
    overflow: hidden;
  }

  .file-button input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }

  .file-button.disabled {
    opacity: 0.5;
    pointer-events: none;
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
