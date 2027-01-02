import type { About, CheckLine, LabelStatus, Page } from '$lib/app/model';
import type { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import type { Cause, RestorePoint } from '$lib/backup/history';
import type { Legends } from '$lib/keycodes/legends';
import type { LayerOverlaySettings, LayerOverlayStatus, OverlayView } from '$lib/layers/model';
import {
  isSameKeyboard,
  type KeyboardRefusal,
  type Native,
  type NativeKeyboardInfo,
} from '$lib/native';
import { DemoPlugins } from '$lib/plugins/demo';
import type { LightsStatus, PluginFolder } from '$lib/plugins/model';
import type { InstalledApp } from '$lib/profiles/apps';
import type { TypingCounts } from '$lib/typing/stats';
import {
  DEFAULT_SCREEN,
  type DisplayInfo,
  type Matter,
  type Place,
  type Profile,
  type ProfilesConfig,
  type ProfilesStatus,
} from '$lib/profiles/model';
import { judge } from './judge';

interface Plugged {
  readonly info: NativeKeyboardInfo;
  readonly keyboard: SimulatedKeyboard;
}

/** Calls every listener with the same event. */
class Listeners<T> {
  private readonly all = new Set<(payload: T) => void>();

  readonly add = async (listener: (payload: T) => void) => {
    this.all.add(listener);
    return () => this.all.delete(listener);
  };

  emit(payload: T): void {
    for (const listener of this.all) listener(payload);
  }
}

const placeOf = ({ list, profile, at }: Matter): Place =>
  profile === undefined ? { list, at } : { list, profile, at };

export const newProfile = (name: string, change: Partial<Profile> = {}): Profile => ({
  name,
  apps: [],
  titleWords: [],
  onlyOwnHotkeys: false,
  bindings: [],
  lighting: [],
  matchScreen: false,
  hotkeyLight: null,
  ...change,
});

/** The desktop app's Rust core, with simulated keyboards that can be plugged in and out. */
export class FakeNative extends DemoPlugins implements Native {
  private current: Plugged | null = null;
  private plugged: Plugged[] = [];
  private lastRequest: Promise<unknown> = Promise.resolve();
  private readonly keyboardChanged = new Listeners<NativeKeyboardInfo | null>();
  private readonly keyboardsChanged = new Listeners<NativeKeyboardInfo[]>();
  private readonly refused = new Listeners<KeyboardRefusal | null>();
  private readonly statusChanged = new Listeners<ProfilesStatus>();
  private readonly overlayShown = new Listeners<OverlayView | null>();
  private readonly atLogin = new Listeners<boolean>();
  private readonly quitAsked = new Listeners<void>();
  private readonly windowChanged = new Listeners<boolean>();
  profiles: ProfilesConfig = {
    paused: false,
    profiles: [newProfile('Default')],
    macros: [],
    snippets: [],
    scenes: [],
    rules: [],
    screen: structuredClone(DEFAULT_SCREEN),
    tapTime: 200,
  };
  displays: DisplayInfo[] = [
    { name: 'DP-1', width: 2560, height: 1440, primary: true },
    { name: 'HDMI-1', width: 1920, height: 1080, primary: false },
  ];
  /** Makes listing displays fail with this message, as on Wayland. */
  displaysError: string | null = null;
  status: ProfilesStatus = {
    paused: false,
    resting: false,
    screen: false,
    app: 'Code.exe',
    profile: 'Default',
    pinned: false,
    onlyOwnHotkeys: false,
    scene: null,
    recentApps: ['Code.exe', 'firefox'],
    notice: null,
    problems: [],
  };
  /** Makes the next change fail with this message, as the Rust core does for invalid settings. */
  rejectSave: string | null = null;
  /** Saving profiles waits for this. */
  slowSave: Promise<void> | null = null;
  /** How often profiles were saved. */
  saves = 0;

  readonly onKeyboardChanged = this.keyboardChanged.add;
  readonly onKeyboardsChanged = this.keyboardsChanged.add;
  readonly onKeyboardRefused = this.refused.add;
  readonly onProfilesStatus = this.statusChanged.add;
  readonly onOverlayShown = this.overlayShown.add;
  readonly onStartAtLogin = this.atLogin.add;
  readonly onQuitAsked = this.quitAsked.add;
  readonly onWindowShown = this.windowChanged.add;
  /** The window is open. It is not after a start at login. */
  open = true;
  /** What was sent to the signals plugin. */
  readonly signals: string[] = [];
  layers: LayerOverlayStatus = { settings: null, problem: null };
  /** What the overlay's window shows when it loads. */
  shown: OverlayView | null = { show: 'hotkeys' };
  startsAtLogin = true;
  labelStatus: LabelStatus = { on: true, takesFocus: false };
  /** What the keys write, or null as on Wayland. */
  legends: Legends | null = null;
  report = 'rust-via 1.2.3\nOther problems: none';
  /** What the core found out about each part, and how often it was asked to look at all anew. */
  checked: CheckLine[] = [];
  checks = 0;
  /** The profile whose hotkeys work in the window now, and every question for that. */
  trying: string | null = null;
  asked: (string | null)[] = [];
  /** What was opened in the browser. */
  readonly pages: Page[] = [];
  unsaved = false;
  /** How often the window said that it asks before quitting. */
  heard = 0;
  running = true;
  folder: PluginFolder = { path: '/home/me/.config/rust-via/plugins', problems: [], notice: null };
  typing: TypingCounts = { enabled: false, since: 0, presses: {}, chatter: {}, fix: false };
  outputs = [
    { name: 'Speakers', current: true },
    { name: 'Headset', current: false },
  ];
  keyboardLayoutNames = ['English (US)', 'Russian'];

  apps: InstalledApp[] = [
    { name: 'Calculator', program: 'CalculatorApp.exe', switches: true },
    { name: 'Control Panel', program: null, switches: false },
    { name: 'Word', program: 'WINWORD.EXE', switches: true },
  ];
  /** How often the apps were read. */
  appsRead = 0;
  refusal: KeyboardRefusal | null = null;
  /** Whether the keys show the keyboard's own lighting, and not a profile's. */
  ownLighting = true;
  /** What this keyboard differs in, such as firmware without a light bar for the app. */
  lights: Partial<LightsStatus> = {};
  /** The plugins that were tried out. */
  readonly tried: string[] = [];
  /** Copies of the setup, the latest first. */
  readonly history: (RestorePoint & { readonly setup: unknown })[] = [];

  /** Plugs a keyboard in. The first one is used until another is chosen. */
  plug(
    keyboard: SimulatedKeyboard,
    name = keyboard.productName,
    serial: string | null = null,
  ): NativeKeyboardInfo {
    const { vendorId, productId } = keyboard;
    const info = { path: `fake:${vendorId}:${productId}`, vendorId, productId, name, serial };
    const plugged = { info, keyboard };
    void keyboard.open();
    this.plugged.push(plugged);
    this.use(this.current ?? plugged);
    return info;
  }

  /** Unplugs the keyboard in use. */
  unplug(): void {
    this.plugged = this.plugged.filter((plugged) => plugged !== this.current);
    this.use(this.plugged[0] ?? null);
  }

  async keyboard(): Promise<NativeKeyboardInfo | null> {
    return this.current?.info ?? null;
  }

  async keyboards(): Promise<NativeKeyboardInfo[]> {
    return this.plugged.map(({ info }) => info);
  }

  async refusedKeyboard(): Promise<KeyboardRefusal | null> {
    return this.refusal;
  }

  /** Finds a keyboard that may not be opened, or no longer. */
  refuse(refusal: KeyboardRefusal | null): void {
    this.refusal = refusal;
    this.refused.emit(refusal);
  }

  async chooseKeyboard({ path }: NativeKeyboardInfo): Promise<void> {
    this.failIfAsked();
    this.use(this.plugged.find(({ info }) => info.path === path) ?? this.current);
  }

  private use(plugged: Plugged | null): void {
    this.current = plugged;
    this.keyboardsChanged.emit(this.plugged.map(({ info }) => info));
    this.keyboardChanged.emit(plugged?.info ?? null);
  }

  /** What of the profiles was not active the last time. */
  private inactive: readonly Place[] = [];

  /** As the core has them. Tests may have put others there. */
  private whole(): ProfilesConfig {
    const inactive = judge(this.profiles, { ...this.profiles, inactive: this.inactive });
    return { ...this.profiles, ...(inactive.length && { inactive: inactive.map(placeOf) }) };
  }

  async getProfiles(): Promise<ProfilesConfig> {
    return structuredClone(this.whole());
  }

  async saveProfiles(config: ProfilesConfig, finished = false): Promise<readonly Place[]> {
    await this.slowSave;
    this.failIfAsked();
    const before = this.whole();
    const after = judge(config, before);
    if (finished && after.length > (before.inactive ?? []).length) throw after.at(-1)!.text;
    const { inactive: _, ...profiles } = structuredClone(config);
    this.profiles = { ...profiles, paused: this.profiles.paused };
    this.inactive = after.map(placeOf);
    this.saves += 1;
    return this.inactive;
  }

  async checkProfiles(config: ProfilesConfig): Promise<Matter[]> {
    return judge(config, this.whole());
  }

  /** Whether the screen light was made one for all, and whether at any price. */
  readonly shared: boolean[] = [];

  async shareScreenLight(anyway: boolean): Promise<void> {
    this.failIfAsked();
    this.shared.push(anyway);
    if (anyway) this.profiles.screen = { ...this.profiles.screen, shared: true };
  }

  async pauseProfiles(paused: boolean): Promise<void> {
    this.profiles.paused = paused;
    this.setStatus({ paused });
    // It counts even when it cannot be saved.
    this.failIfAsked();
  }

  async dismissProfilesNotice(): Promise<void> {
    this.setStatus({ notice: null });
  }

  async profilesStatus(): Promise<ProfilesStatus> {
    return { ...this.status };
  }

  /** Changes the status, as the Rust core does when another app comes to the front. */
  setStatus(change: Partial<ProfilesStatus>): void {
    this.status = { ...this.status, ...change };
    this.statusChanged.emit({ ...this.status });
  }

  override async configurePlugin(id: string, settings: object): Promise<void> {
    this.failIfAsked();
    return super.configurePlugin(id, settings);
  }

  override async lightsStatus(): Promise<LightsStatus> {
    const status = await super.lightsStatus();
    return { ...status, own: status.own && this.ownLighting, ...this.lights };
  }

  override async turnLightsOff(off: boolean): Promise<void> {
    this.failIfAsked();
    return super.turnLightsOff(off);
  }

  override async pluginsFolder(): Promise<PluginFolder> {
    return this.folder;
  }

  override async sendSignal(words: readonly string[]): Promise<void> {
    this.failIfAsked();
    this.signals.push(words.join(' '));
  }

  override async showPlugin(id: string): Promise<boolean> {
    this.failIfAsked();
    this.tried.push(id);
    return super.showPlugin(id);
  }

  async stayWithProfile(name: string | null): Promise<void> {
    this.failIfAsked();
    this.setStatus({ pinned: name !== null, profile: name ?? 'Default' });
  }

  async tryHotkeys(profile: string | null): Promise<boolean> {
    this.asked.push(profile);
    this.trying = null;
    this.failIfAsked();
    this.trying = profile;
    return profile !== null;
  }

  async endScene(): Promise<void> {
    this.setStatus({ scene: null });
  }

  async soundOutputs() {
    return this.outputs;
  }

  async keyboardLayouts(): Promise<string[]> {
    return this.keyboardLayoutNames;
  }

  async installedApps(): Promise<InstalledApp[]> {
    this.appsRead += 1;
    this.failIfAsked();
    return this.apps;
  }

  /** Shows the hotkeys or a layer, as holding their key does, or a label. */
  showOverlay(view: OverlayView | null = { show: 'hotkeys' }): void {
    this.shown = view;
    this.overlayShown.emit(view);
  }

  async overlayView(): Promise<OverlayView | null> {
    return this.shown;
  }

  async about(): Promise<About> {
    return { version: '1.2.3', startsAtLogin: this.startsAtLogin };
  }

  /** From the window or the tray. */
  async startAtLogin(on: boolean): Promise<void> {
    this.failIfAsked();
    this.startsAtLogin = on;
    this.atLogin.emit(on);
  }

  async labels(): Promise<LabelStatus> {
    return this.labelStatus;
  }

  async turnLabels(on: boolean): Promise<void> {
    this.failIfAsked();
    this.labelStatus = { ...this.labelStatus, on };
  }

  async keyLegends(): Promise<Legends | null> {
    return this.legends;
  }

  async checkEverything(again: boolean): Promise<CheckLine[]> {
    if (again) this.checks++;
    return this.checked;
  }

  async problemReport(): Promise<string> {
    return this.report;
  }

  async openPage(page: Page): Promise<void> {
    this.failIfAsked();
    this.pages.push(page);
  }

  async noteUnsaved(unsaved: boolean): Promise<void> {
    this.unsaved = unsaved;
  }

  /** Quit in the tray, which asks when something is not saved. */
  quitFromTray(): void {
    if (this.unsaved) this.quitAsked.emit();
    else void this.quit();
  }

  async quitHeard(): Promise<void> {
    this.heard += 1;
  }

  async quit(): Promise<void> {
    this.running = false;
  }

  /** How large the window is drawn. */
  factor = 1;
  async zoom(factor: number): Promise<void> {
    this.factor = factor;
  }

  async windowShown(): Promise<boolean> {
    return this.open;
  }

  /** Closes the window, which goes on in the tray, or has it back. */
  showWindow(open: boolean): void {
    this.open = open;
    this.windowChanged.emit(open);
  }

  async layerOverlay(): Promise<LayerOverlayStatus> {
    return structuredClone(this.layers);
  }

  async configureLayerOverlay(settings: LayerOverlaySettings): Promise<void> {
    this.failIfAsked();
    this.layers = { settings, problem: null };
  }

  async typingStats(): Promise<TypingCounts> {
    return this.typing;
  }

  async enableTypingStats(enabled: boolean): Promise<void> {
    this.failIfAsked();
    this.typing = { ...this.typing, enabled };
  }

  async fixDoublePresses(fix: boolean): Promise<void> {
    this.failIfAsked();
    this.typing = { ...this.typing, fix };
  }

  async clearTypingStats(): Promise<void> {
    this.typing = { ...this.typing, presses: {}, chatter: {} };
  }

  override async screenDisplays(): Promise<DisplayInfo[]> {
    if (this.displaysError) throw this.displaysError;
    return structuredClone(this.displays);
  }

  async keepRestorePoint(cause: Cause, setup: object): Promise<void> {
    this.failIfAsked();
    const copy = JSON.parse(JSON.stringify(setup)) as { name?: string; layers?: unknown };
    const last = this.history[0];
    // As in the core: one that holds nothing new is not kept.
    if (
      last &&
      JSON.stringify({ ...(last.setup as object), ...copy }) === JSON.stringify(last.setup)
    )
      return;
    const id = Math.max(Date.now(), (last?.id ?? 0) + 1);
    this.history.unshift({ id, cause, keyboard: copy.layers ? copy.name! : null, setup: copy });
  }

  async restorePoints(): Promise<RestorePoint[]> {
    return this.history.map(({ id, cause, keyboard }) => ({ id, cause, keyboard }));
  }

  async readRestorePoint(id: number): Promise<unknown> {
    const found = this.history.find((point) => point.id === id);
    if (!found) throw 'this restore point is no longer there';
    return structuredClone(found.setup);
  }

  private failIfAsked(): void {
    const problem = this.rejectSave;
    this.rejectSave = null;
    if (problem) throw problem;
  }

  /** One at a time, as in the Rust core. */
  viaRequest(command: Uint8Array, to?: NativeKeyboardInfo): Promise<Uint8Array> {
    const reply = this.lastRequest.then(() => this.ask(command, to));
    this.lastRequest = reply.catch(() => undefined);
    return reply;
  }

  private async ask(command: Uint8Array, to = this.current?.info): Promise<Uint8Array> {
    const keyboard = this.current?.keyboard;
    if (!keyboard) throw new Error('no keyboard is connected');
    if (!isSameKeyboard(this.current!.info, to ?? null))
      throw new Error('another keyboard is in use now');
    return new Promise((resolve, reject) => {
      const stop = keyboard.onInputReport((reply) => {
        stop();
        resolve(reply);
      });
      keyboard.sendReport(command).catch(reject);
    });
  }
}
