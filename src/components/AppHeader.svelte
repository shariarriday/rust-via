<script lang="ts">
  import Icon from './common/Icon.svelte';
  import type { NativeKeyboardInfo } from '$lib/native';
  import type { KeyboardController } from '$lib/state/keyboard-controller.svelte';
  import type { PluginsStore } from '$lib/state/plugins.svelte';
  import type { ToastStore } from '$lib/state/toasts.svelte';
  import { errorMessage } from '$lib/utils/async';

  interface Props {
    controller: KeyboardController;
    plugins: PluginsStore;
    toasts: ToastStore;
    /** Every keyboard that is plugged in, and the one in use. */
    keyboards: readonly NativeKeyboardInfo[];
    plugged: NativeKeyboardInfo | null;
    onchoose: (info: NativeKeyboardInfo) => Promise<void>;
  }

  let { controller, plugins, toasts, keyboards, plugged, onchoose }: Props = $props();
  let identifying = $state(false);

  async function identify() {
    identifying = true;
    try {
      await controller.identify();
    } catch (error) {
      toasts.push('error', `Identify failed: ${errorMessage(error)}`);
    } finally {
      identifying = false;
    }
  }

  async function switchLights() {
    try {
      const off = !plugins.lights.off;
      // An edit still waiting to be saved would otherwise save "off" along.
      if (off) await controller.flushPendingWrites();
      await plugins.turnOff(off);
    } catch (error) {
      toasts.push('error', `Could not switch the lights: ${errorMessage(error)}`);
    }
  }

  async function choose(select: HTMLSelectElement) {
    const info = keyboards[select.selectedIndex];
    try {
      if (info) await onchoose(info);
    } catch (error) {
      select.value = plugged?.path ?? '';
      toasts.push('error', `Could not switch keyboards: ${errorMessage(error)}`);
    }
  }
</script>

<header class="header">
  <div class="brand">
    <img src="./favicon.svg" alt="" width="30" height="30" />
    <span class="title">rust-via</span>
  </div>

  <div class="right">
    {#if keyboards.length > 1 && !controller.isDemo}
      <select
        aria-label="Keyboard"
        value={plugged?.path}
        onchange={(event) => choose(event.currentTarget)}
      >
        {#each keyboards as keyboard (keyboard.path)}
          <option value={keyboard.path}>{keyboard.name}</option>
        {/each}
      </select>
    {/if}
    {#if controller.ready}
      <div class="device" aria-live="polite">
        <span class="dot" aria-hidden="true"></span>
        <span class="name">{controller.productName}</span>
        {#if controller.isDemo}<span class="badge">Demo</span>{/if}
      </div>
    {/if}
    <!-- The lights need no definition of the keyboard. -->
    {#if controller.ready || plugged}
      <button
        class="btn btn-sm lights"
        aria-pressed={plugins.lights.off}
        onclick={switchLights}
        title="Turn every light on the keyboard off or back on"
      >
        <Icon name="lighting" size={16} />
        <span class="label">RGB off</span>
      </button>
    {/if}
    {#if controller.ready}
      <button
        class="btn btn-ghost btn-sm"
        onclick={identify}
        disabled={identifying}
        title="Blink the keyboard's lighting"
      >
        <Icon name="identify" size={16} />
        <span class="label">{identifying ? 'Blinking…' : 'Identify'}</span>
      </button>
      <button class="btn btn-sm" onclick={() => controller.disconnect()}>
        <Icon name="power" size={16} />
        <span class="label">Disconnect</span>
      </button>
    {/if}
  </div>
</header>

<style>
  .header {
    position: sticky;
    top: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    gap: 1rem;
    min-height: 3.5rem;
    padding: 0.55rem 1.25rem;
    background: color-mix(in srgb, var(--bg) 80%, transparent);
    backdrop-filter: blur(12px);
    border-bottom: 1px solid var(--border);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 0.65rem;
    font-weight: 750;
    font-size: 1.02rem;
    letter-spacing: 0.01em;
  }

  .brand img {
    display: block;
    border-radius: 8px;
  }

  .right {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
    margin-left: auto;
  }

  /* On a narrow window the names of keyboards give way, and nothing else. */
  .right select {
    min-width: 3rem;
  }

  .right :is(.btn, .badge, .dot) {
    flex: none;
  }

  .device {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-right: 0.4rem;
    padding: 0.3rem 0.75rem;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface);
    font-size: 0.9rem;
  }

  .name {
    max-width: 14rem;
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--success);
    box-shadow: 0 0 0 3px var(--success-soft);
  }

  .badge {
    padding: 0.02rem 0.45rem;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 0.7rem;
    font-weight: 750;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  @media (max-width: 720px) {
    /* Icon-only buttons on small screens; the label stays for screen readers. */
    .label {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip: rect(0 0 0 0);
      white-space: nowrap;
    }

    .device {
      margin-right: 0;
    }
  }

  @media (max-width: 480px) {
    .header {
      gap: 0.5rem;
      padding-inline: 0.75rem;
    }

    /* The picture is enough to see here. */
    .title {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip: rect(0 0 0 0);
    }
  }
</style>
