import { describe, expect, it, vi } from 'vitest';
import { InstallPrompt, type BeforeInstallPromptEvent } from './install.svelte';

/** A window stand-in that can pretend to be an installed app. */
function fakeWindow(standalone = false): Window {
  const target = new EventTarget() as EventTarget & { matchMedia: Window['matchMedia'] };
  target.matchMedia = ((query: string) => ({
    matches: standalone && query === '(display-mode: standalone)',
  })) as unknown as Window['matchMedia'];
  return target as unknown as Window;
}

function installEvent(outcome: 'accepted' | 'dismissed') {
  const event = new Event('beforeinstallprompt', { cancelable: true }) as BeforeInstallPromptEvent;
  const prompt = vi.fn(() => Promise.resolve());
  Object.assign(event, { prompt, userChoice: Promise.resolve({ outcome }) });
  return { event, prompt };
}

describe('InstallPrompt', () => {
  it('becomes available when the browser offers installation', () => {
    const win = fakeWindow();
    const install = new InstallPrompt(win);
    expect(install.available).toBe(false);

    const { event } = installEvent('accepted');
    win.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
    expect(install.available).toBe(true);
    expect(install.installed).toBe(false);
  });

  it('shows the browser dialog and reports when the app was installed', async () => {
    const win = fakeWindow();
    const install = new InstallPrompt(win);
    const { event, prompt } = installEvent('accepted');
    win.dispatchEvent(event);

    await expect(install.install()).resolves.toBe(true);
    expect(prompt).toHaveBeenCalledOnce();
    expect(install.available).toBe(false);
    expect(install.installed).toBe(true);
    // Each browser event can only be used once.
    await expect(install.install()).resolves.toBe(false);
  });

  it('stays uninstalled when the user dismisses the dialog', async () => {
    const win = fakeWindow();
    const install = new InstallPrompt(win);
    win.dispatchEvent(installEvent('dismissed').event);
    await expect(install.install()).resolves.toBe(false);
    expect(install.installed).toBe(false);
  });

  it('notices installation from the browser menu and standalone windows', () => {
    const win = fakeWindow();
    const install = new InstallPrompt(win);
    win.dispatchEvent(installEvent('accepted').event);
    win.dispatchEvent(new Event('appinstalled'));
    expect(install.available).toBe(false);
    expect(install.installed).toBe(true);

    expect(new InstallPrompt(fakeWindow(true)).installed).toBe(true);
  });

  it('does nothing without a window', async () => {
    const install = new InstallPrompt(null);
    expect(install.available).toBe(false);
    await expect(install.install()).resolves.toBe(false);
  });
});
