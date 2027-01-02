import { vi } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { DefinitionRegistry } from '$lib/definition/registry';
import { createDemoKeyboard } from '$lib/device/demo';
import type { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { ConfirmStore } from '$lib/state/confirm.svelte';
import { KeyboardController } from '$lib/state/keyboard-controller.svelte';
import { DemoPlugins } from '$lib/plugins/demo';
import { PluginsStore } from '$lib/state/plugins.svelte';
import { ToastStore } from '$lib/state/toasts.svelte';
import { MemoryStorage } from './fixtures';

/** A controller connected to the demo NUT65, plus the stores the UI needs. */
export async function connectedDemo(
  device: SimulatedKeyboard = createDemoKeyboard(),
  { demo = true, storage }: { demo?: boolean; storage?: MemoryStorage } = {},
) {
  const toasts = new ToastStore();
  const confirm = new ConfirmStore();
  const registry = new DefinitionRegistry(new MemoryStorage(), [NUT65_DEFINITION]);
  const notify = vi.fn(toasts.push);
  const controller = new KeyboardController({
    registry,
    notify,
    saveDelayMs: 0,
    storage: storage ?? null,
  });
  await controller.connect(device, { demo });
  const plugins = new PluginsStore(new DemoPlugins());
  return { controller, device, toasts, confirm, registry, notify, plugins };
}
