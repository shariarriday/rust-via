/** Chrome's `beforeinstallprompt` event, which is not in the DOM typings. */
export interface BeforeInstallPromptEvent extends Event {
  prompt(): Promise<void>;
  readonly userChoice: Promise<{ readonly outcome: 'accepted' | 'dismissed' }>;
}

/**
 * Tracks whether the app can be installed as a desktop app, and offers the
 * browser's install dialog on demand (Chrome, Edge and other Chromium browsers).
 */
export class InstallPrompt {
  /** The browser is ready to show its install dialog. */
  available = $state(false);
  /** Running as an installed app, or installed during this visit. */
  installed = $state(false);

  #event: BeforeInstallPromptEvent | null = null;

  constructor(target: Window | null = typeof window === 'undefined' ? null : window) {
    if (!target) return;
    this.installed = target.matchMedia?.('(display-mode: standalone)').matches ?? false;
    target.addEventListener('beforeinstallprompt', (event) => {
      // Keep the event so the install button can show the dialog later.
      event.preventDefault();
      this.#event = event as BeforeInstallPromptEvent;
      this.available = true;
    });
    target.addEventListener('appinstalled', () => {
      this.#event = null;
      this.available = false;
      this.installed = true;
    });
  }

  /** Shows the install dialog. Resolves to whether the user installed the app. */
  async install(): Promise<boolean> {
    const event = this.#event;
    if (!event) return false;
    // The browser allows each event to be prompted only once.
    this.#event = null;
    this.available = false;
    await event.prompt();
    const { outcome } = await event.userChoice;
    if (outcome === 'accepted') this.installed = true;
    return outcome === 'accepted';
  }
}
