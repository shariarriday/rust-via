import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { About, AppBackend, LabelStatus } from '$lib/app/model';
import type { HistoryBackend } from '$lib/backup/history';
import type { Legends } from '$lib/keycodes/legends';
import type { LayerBackend, LayerOverlayStatus, OverlayView } from '$lib/layers/model';
import type { QuietSettings } from '$lib/lighting/quiet';
import type {
  Beginning,
  LightsStatus,
  PluginBackend,
  PluginFolder,
  PluginStatus,
} from '$lib/plugins/model';
import type { InstalledApp } from '$lib/profiles/apps';
import type {
  Matter,
  Place,
  ProfilesConfig,
  ProfilesStatus,
  SoundOutput,
} from '$lib/profiles/model';
import type { TypingBackend, TypingCounts } from '$lib/typing/stats';

/** A VIA keyboard found by the desktop app. */
export interface NativeKeyboardInfo {
  readonly path: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly name: string;
  /** Tells two of one model apart, where the maker gave it one. */
  readonly serial?: string | null;
}

/** Linux can give the path of one that was unplugged to another one. */
export const isSameKeyboard = (a: NativeKeyboardInfo | null, b: NativeKeyboardInfo | null) =>
  a?.path === b?.path && a?.vendorId === b?.vendorId && a?.productId === b?.productId;

/** Why the desktop app uses no keyboard, although one may be plugged in. */
export interface KeyboardRefusal {
  /** The keyboard that cannot be opened; null when none can even be looked for. */
  readonly keyboard: NativeKeyboardInfo | null;
  /** In the system's own words. */
  readonly reason: string;
  /** `linux` or `windows`. */
  readonly system: string;
}

/** The keyboards the desktop app reaches. */
export interface KeyboardBackend {
  /** The keyboard the Rust core is connected to, if any. */
  keyboard(): Promise<NativeKeyboardInfo | null>;
  /** Called whenever another keyboard is in use, or none. Resolves to an unsubscribe function. */
  onKeyboardChanged(listener: (info: NativeKeyboardInfo | null) => void): Promise<() => void>;
  /** Every VIA keyboard that is plugged in. */
  keyboards(): Promise<NativeKeyboardInfo[]>;
  onKeyboardsChanged(listener: (all: NativeKeyboardInfo[]) => void): Promise<() => void>;
  /** Why no keyboard is in use, if one was found that cannot be. */
  refusedKeyboard(): Promise<KeyboardRefusal | null>;
  onKeyboardRefused(listener: (refusal: KeyboardRefusal | null) => void): Promise<() => void>;
  /** Uses this keyboard, now and whenever several are plugged in. */
  chooseKeyboard(info: NativeKeyboardInfo): Promise<void>;
  /**
   * Sends one VIA command and resolves with the 32-byte reply. It fails when the keyboard in use
   * is not that one any more.
   */
  viaRequest(command: Uint8Array, to: NativeKeyboardInfo): Promise<Uint8Array>;
}

/** Runs hotkeys, macros and per-app profiles in the background. */
export interface ProfilesBackend {
  getProfiles(): Promise<ProfilesConfig>;
  /**
   * Checks and saves profiles; rejects with a message naming what is wrong. What is unfinished
   * is kept without being active, unless everything new has to be `finished`. Resolves to what
   * is not active.
   */
  saveProfiles(config: ProfilesConfig, finished?: boolean): Promise<readonly Place[]>;
  /** What is unfinished or wrong in profiles while they are edited. Saves nothing. */
  checkProfiles(config: ProfilesConfig): Promise<Matter[]>;
  pauseProfiles(paused: boolean): Promise<void>;
  /**
   * Lets the saved hotkeys work in this window for a second longer, as in the app of a profile;
   * null has them rest at once. Resolves to whether they work.
   */
  tryHotkeys(profile: string | null): Promise<boolean>;
  /** The user has read what happened to the profiles. */
  dismissProfilesNotice(): Promise<void>;
  profilesStatus(): Promise<ProfilesStatus>;
  onProfilesStatus(listener: (status: ProfilesStatus) => void): Promise<() => void>;
  /** Stays with a profile, whatever app is in front; null follows apps again. */
  stayWithProfile(name: string | null): Promise<void>;
  /** Goes back to the profile's lighting. */
  endScene(): Promise<void>;
  /** Called in the overlay's window whenever it is to show something else, or null for nothing. */
  onOverlayShown(listener: (view: OverlayView | null) => void): Promise<() => void>;
  /**
   * Has profiles follow the screen as the screen light does: only where nobody sees a
   * difference, unless `anyway`.
   */
  shareScreenLight(anyway: boolean): Promise<void>;
  /** The devices that can play sound. */
  soundOutputs(): Promise<SoundOutput[]>;
  /** What the computer's keyboard layouts are called; rejects where nobody can tell. */
  keyboardLayouts(): Promise<string[]>;
  /** The apps there are to open. Reads them anew, which takes a moment. */
  installedApps(): Promise<InstalledApp[]>;
}

/**
 * What the desktop app's Rust core offers the UI. Absent when the UI runs in a
 * plain browser (development and demo), where only the simulated keyboard works.
 */
export interface Native
  extends
    KeyboardBackend,
    ProfilesBackend,
    PluginBackend,
    TypingBackend,
    LayerBackend,
    HistoryBackend,
    AppBackend {}

/** Listens to an event of the core. */
const on =
  <T>(event: string) =>
  (listener: (payload: T) => void) =>
    listen<T>(event, ({ payload }) => listener(payload));

/** The Rust core of the desktop app, or null in a plain browser. */
export function tauriNative(): Native | null {
  if (!isTauri()) return null;
  return {
    keyboard: () => invoke('keyboard'),
    onKeyboardChanged: on<NativeKeyboardInfo | null>('keyboard-changed'),
    keyboards: () => invoke('keyboards'),
    onKeyboardsChanged: on<NativeKeyboardInfo[]>('keyboards-changed'),
    refusedKeyboard: () => invoke('refused_keyboard'),
    onKeyboardRefused: on<KeyboardRefusal | null>('keyboard-refused'),
    chooseKeyboard: ({ vendorId, productId }) =>
      invoke('choose_keyboard', { model: { vendorId, productId } }),
    viaRequest: async (command, { path, vendorId, productId }) =>
      Uint8Array.from(
        await invoke<number[]>('via_request', {
          path,
          model: { vendorId, productId },
          command: Array.from(command),
        }),
      ),
    getProfiles: () => invoke('get_profiles'),
    saveProfiles: (config, finished = false) => invoke('save_profiles', { config, finished }),
    checkProfiles: (config) => invoke('check_profiles', { config }),
    pauseProfiles: (paused) => invoke('pause_profiles', { paused }),
    tryHotkeys: (profile) => invoke('try_hotkeys', { profile }),
    dismissProfilesNotice: () => invoke('dismiss_profiles_notice'),
    profilesStatus: () => invoke('profiles_status'),
    onProfilesStatus: on<ProfilesStatus>('profiles-status'),
    stayWithProfile: (name) => invoke('stay_with_profile', { name }),
    endScene: () => invoke('end_scene'),
    onOverlayShown: on<OverlayView | null>('overlay-shown'),
    layerOverlay: () => invoke<LayerOverlayStatus>('layer_overlay'),
    configureLayerOverlay: (settings) => invoke('configure_layer_overlay', { settings }),
    overlayView: () => invoke<OverlayView | null>('overlay_view'),
    screenDisplays: () => invoke('screen_displays'),
    soundOutputs: () => invoke('sound_outputs'),
    keyboardLayouts: () => invoke('keyboard_layouts'),
    installedApps: () => invoke('installed_apps'),
    plugins: () => invoke<PluginStatus[]>('plugins'),
    configurePlugin: (id, settings) => invoke('configure_plugin', { id, settings }),
    enablePlugin: (id, enabled, begun = null) => invoke('enable_plugin', { id, enabled, begun }),
    turnOnPlugin: (id) => invoke<Beginning>('turn_on_plugin', { id }),
    shareScreenLight: (anyway) => invoke('share_screen_light', { anyway }),
    orderPlugins: (ids) => invoke('order_plugins', { ids }),
    pluginsFolder: () => invoke<PluginFolder>('plugins_folder'),
    sendSignal: (words) => invoke('send_signal', { words }),
    showPlugin: (id) => invoke('show_plugin', { id }),
    lightsStatus: () => invoke<LightsStatus>('lights_status'),
    turnLightsOff: (off) => invoke('turn_lights_off', { off }),
    onLightsOff: on<boolean>('lights-off'),
    quietLights: () => invoke<QuietSettings>('quiet_lights'),
    configureQuietLights: (quiet) => invoke('configure_quiet_lights', { quiet }),
    typingStats: () => invoke<TypingCounts>('typing_stats'),
    enableTypingStats: (enabled) => invoke('enable_typing_stats', { enabled }),
    fixDoublePresses: (fix) => invoke('fix_double_presses', { fix }),
    clearTypingStats: () => invoke('clear_typing_stats'),
    keepRestorePoint: (cause, setup, spare) =>
      invoke('keep_restore_point', { cause, setup, spare }),
    restorePoints: () => invoke('restore_points'),
    readRestorePoint: (id) => invoke('read_restore_point', { id }),
    about: () => invoke<About>('about'),
    startAtLogin: (on) => invoke('start_at_login', { on }),
    onStartAtLogin: on<boolean>('start-at-login'),
    labels: () => invoke<LabelStatus>('labels'),
    turnLabels: (on) => invoke('turn_labels', { on }),
    keyLegends: () => invoke<Legends | null>('key_legends'),
    checkEverything: (again) => invoke('check_everything', { again }),
    problemReport: () => invoke('problem_report'),
    openPage: (page) => invoke('open_page', { page }),
    noteUnsaved: (unsaved) => invoke('note_unsaved', { unsaved }),
    onQuitAsked: on<void>('quit-asked'),
    windowShown: () => invoke('window_shown'),
    onWindowShown: on<boolean>('window-shown'),
    zoom: (factor) => invoke('zoom', { factor }),
    quitHeard: () => invoke('quit_heard'),
    quit: () => invoke('quit'),
  };
}
