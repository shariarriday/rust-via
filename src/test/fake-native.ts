import type { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import type { Native, NativeKeyboardInfo } from '$lib/native';
import type { ProfilesConfig, ProfilesStatus } from '$lib/profiles/model';

/** The desktop app's Rust core, with a simulated keyboard that can be plugged in and out. */
export class FakeNative implements Native {
  private current: { info: NativeKeyboardInfo; keyboard: SimulatedKeyboard } | null = null;
  private readonly listeners = new Set<(info: NativeKeyboardInfo | null) => void>();
  private readonly statusListeners = new Set<(status: ProfilesStatus) => void>();
  profiles: ProfilesConfig = {
    paused: false,
    profiles: [{ name: 'Default', apps: [], bindings: [], lighting: [] }],
  };
  status: ProfilesStatus = {
    paused: false,
    resting: false,
    app: 'Code.exe',
    profile: 'Default',
    recentApps: ['Code.exe', 'firefox'],
    problems: [],
  };
  /** Makes the next save or pause fail with this message, as the Rust core does for invalid profiles. */
  rejectSave: string | null = null;

  plug(keyboard: SimulatedKeyboard, name = keyboard.productName): NativeKeyboardInfo {
    const info = {
      path: `fake:${keyboard.vendorId}:${keyboard.productId}`,
      vendorId: keyboard.vendorId,
      productId: keyboard.productId,
      name,
    };
    this.current = { info, keyboard };
    void keyboard.open();
    for (const listener of this.listeners) listener(info);
    return info;
  }

  unplug(): void {
    this.current = null;
    for (const listener of this.listeners) listener(null);
  }

  async keyboard(): Promise<NativeKeyboardInfo | null> {
    return this.current?.info ?? null;
  }

  async onKeyboardChanged(listener: (info: NativeKeyboardInfo | null) => void) {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  async getProfiles(): Promise<ProfilesConfig> {
    return structuredClone(this.profiles);
  }

  async saveProfiles(config: ProfilesConfig): Promise<void> {
    this.failIfAsked();
    this.profiles = { ...structuredClone(config), paused: this.profiles.paused };
  }

  async pauseProfiles(paused: boolean): Promise<void> {
    this.failIfAsked();
    this.profiles.paused = paused;
    this.setStatus({ paused });
  }

  async profilesStatus(): Promise<ProfilesStatus> {
    return { ...this.status };
  }

  async onProfilesStatus(listener: (status: ProfilesStatus) => void) {
    this.statusListeners.add(listener);
    return () => this.statusListeners.delete(listener);
  }

  private failIfAsked(): void {
    const problem = this.rejectSave;
    this.rejectSave = null;
    if (problem) throw problem;
  }

  /** Changes the status, as the Rust core does when another app comes to the front. */
  setStatus(change: Partial<ProfilesStatus>): void {
    this.status = { ...this.status, ...change };
    for (const listener of this.statusListeners) listener({ ...this.status });
  }

  async viaRequest(command: Uint8Array): Promise<Uint8Array> {
    const keyboard = this.current?.keyboard;
    if (!keyboard) throw new Error('no keyboard is connected');
    return new Promise((resolve) => {
      const stop = keyboard.onInputReport((reply) => {
        stop();
        resolve(reply);
      });
      void keyboard.sendReport(command);
    });
  }
}
