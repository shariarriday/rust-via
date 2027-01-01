import type { QuietSettings } from '$lib/lighting/quiet';
import type { Color, Frame } from '$lib/lighting/strip';
import type { DisplayInfo, Following } from '$lib/profiles/model';
import type { Field } from './fields';

/** A plugin as the app's core reports it (src-tauri/src/plugins). */
export interface PluginStatus {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  /** The program of an external plugin; null for built-in ones. */
  readonly program: string | null;
  /** What its settings are, when it says so instead of having an editor. */
  readonly fields: readonly Field[];
  readonly enabled: boolean;
  /** Whether the user has had it on; null if an older version left that open. */
  readonly begun: boolean | null;
  readonly settings: object;
  /** Live data for the plugin's settings, such as usage limits. */
  readonly readings: unknown;
  readonly problem: string | null;
  /** It has something to show now, whether it gets the lights or not. */
  readonly showing: boolean;
  /** What it showed last needs a light bar. */
  readonly onlyOnStrip: boolean;
}

/** What came of turning a plugin on. */
export interface Beginning {
  /** It has never been on before. */
  readonly first: boolean;
  /** It lights the keys from now on, as this keyboard has no light bar to draw on. */
  readonly lightsKeys: boolean;
}

/** What the lights show, and why (src-tauri/src/lighting). */
export interface LightsStatus {
  readonly off: boolean;
  readonly strip: 'idle' | 'unsupported' | 'ready' | 'showing' | 'error';
  /** The plugin drawing on the light bar, and what it draws. */
  readonly owner: string | null;
  readonly frame: Frame | null;
  /** The colour a plugin gives the keys. */
  readonly keys: Color | null;
  /** The plugin that has the keys, or gets them once this window is not in front. */
  readonly keysOwner: string | null;
  /** The same for single keys. */
  readonly marksOwner: string | null;
  /** Whether single keys can be lit. */
  readonly singleKeys: boolean;
  /** Whether the keys show the lighting saved on the keyboard. */
  readonly own: boolean;
  readonly problem: string | null;
}

export const NO_LIGHTS: LightsStatus = {
  off: false,
  strip: 'idle',
  owner: null,
  frame: null,
  keys: null,
  keysOwner: null,
  marksOwner: null,
  singleKeys: false,
  own: false,
  problem: null,
};

/** How long a plugin that is tried out goes first. */
export const TRIAL_MS = 5000;

/** Where the user puts plugins of their own. */
export interface PluginFolder {
  readonly path: string;
  /** What is wrong with those that cannot be used. */
  readonly problems: readonly string[];
  /** Why the settings of all plugins had to start afresh. */
  readonly notice: string | null;
}

/** Runs plugins and the lights: the desktop app's core, or `DemoPlugins` in the demo. */
export interface PluginBackend {
  plugins(): Promise<PluginStatus[]>;
  /** Takes on edited settings; rejects with what is wrong with them. */
  configurePlugin(id: string, settings: object): Promise<void>;
  /**
   * Puts a plugin back as it was, or turns it off. `begun` says that the user has had it on
   * before, and has chosen its settings.
   */
  enablePlugin(id: string, enabled: boolean, begun?: boolean | null): Promise<void>;
  /**
   * Turns a plugin on for the user. The first time ever, it is made to light the keys where
   * there is no light bar to draw on.
   */
  turnOnPlugin(id: string): Promise<Beginning>;
  /** Sets which plugins go first when several want the same lights. */
  orderPlugins(ids: readonly string[]): Promise<void>;
  /** Null when there can be none. */
  pluginsFolder(): Promise<PluginFolder | null>;
  /** Flashes the lights, as `rust-via --signal` does with these words. */
  sendSignal(words: readonly string[]): Promise<void>;
  /**
   * Lets a plugin go first for five seconds, also on the keys while this window is in front.
   * Resolves to whether it has anything to show now.
   */
  showPlugin(id: string): Promise<boolean>;
  lightsStatus(): Promise<LightsStatus>;
  turnLightsOff(off: boolean): Promise<void>;
  /** When the lights go out or dim by themselves. */
  quietLights(): Promise<QuietSettings>;
  configureQuietLights(settings: QuietSettings): Promise<void>;
  /** Called when the lights go off or on, also from the tray or a hotkey. */
  onLightsOff(listener: (off: boolean) => void): Promise<() => void>;
  /** The displays the lights can follow, the primary one first. */
  screenDisplays(): Promise<DisplayInfo[]>;
}

/** Settings of the music plugin. */
export interface MusicSettings {
  style: 'spectrum' | 'pulse' | 'level';
  rainbow: boolean;
  color: string;
  sensitivity: number;
  smoothing: number;
  keys: boolean;
}

/** The id of the screen light. Its settings are also for profiles that match the screen. */
export const SCREEN_LIGHT = 'ambient';

/** Settings of the screen light. */
export interface ScreenLight extends Following {
  keys: boolean;
}
