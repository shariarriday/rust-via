<script lang="ts">
  import MacroEditor from './MacroEditor.svelte';
  import type { MacroAction } from '$lib/macros/types';
  import type { ConfirmStore } from '$lib/state/confirm.svelte';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';

  interface Props {
    controller: KeyboardController;
    toasts: ToastStore;
    confirm: ConfirmStore;
  }

  let { controller, toasts, confirm }: Props = $props();

  async function save(macros: MacroAction[][]): Promise<boolean> {
    try {
      await controller.saveMacros(macros);
      toasts.push('success', 'Macros saved to the keyboard.');
      return true;
    } catch (error) {
      toasts.push('error', `Could not save macros: ${errorMessage(error)}`);
      return false;
    }
  }

  async function clearAll() {
    const ok = await confirm.ask({
      title: 'Clear all keyboard macros?',
      message:
        'Every macro stored in the keyboard will be erased. Computer macros stay. This cannot be undone.',
      confirmLabel: 'Clear macros',
      danger: true,
    });
    if (!ok) return;
    try {
      await controller.resetMacros();
      toasts.push('success', 'All macros cleared.');
    } catch (error) {
      toasts.push('error', `Could not clear macros: ${errorMessage(error)}`);
    }
  }
</script>

{#if controller.codec && controller.info}
  {#key controller.macros}
    <MacroEditor
      macros={controller.macros}
      count={controller.info.macroCount}
      codec={controller.codec}
      protocolVersion={controller.info.protocolVersion}
      bufferSize={controller.info.macroBufferSize}
      measure={(macros) => controller.macroSize(macros)}
      draft={controller.macroDraft}
      ondraft={(draft) => (controller.macroDraft = draft)}
      onsave={save}
      onclear={clearAll}
    />
  {/key}
{/if}
