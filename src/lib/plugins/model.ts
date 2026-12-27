import type { Color, Frame } from '$lib/lighting/strip';
import type { DisplayInfo } from '$lib/profiles/model';

/** A plugin as the app's core reports it (src-tauri/src/plugins). */
export interface PluginStatus {
  readonly id: string;
  readonly name: string;
  readonly description: string;
  /** The program of an external plugin; null for built-in ones. */
  readonly program: string | null;
  readonly enabled: boolean;
  readonly settings: object;
  /** Live data for the plugin's settings, such as usage limits. */
  readonly readings: unknown;
  readonly problem: string | null;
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
  readonly problem: string | null;
}

export const NO_LIGHTS: LightsStatus = {
  off: false,
  strip: 'idle',
  owner: null,
  frame: null,
  keys: null,
  problem: null,
};

/** Runs plugins and the lights: the desktop app's core, or `DemoPlugins` in the demo. */
export interface PluginBackend {
  plugins(): Promise<PluginStatus[]>;
  /** Takes on edited settings; rejects with what is wrong with them. */
  configurePlugin(id: string, settings: object): Promise<void>;
  enablePlugin(id: string, enabled: boolean): Promise<void>;
  /** Sets which plugins go first when several want the same lights. */
  orderPlugins(ids: readonly string[]): Promise<void>;
  /** Where the user puts plugins of their own; null when that is not possible. */
  pluginsFolder(): Promise<string | null>;
  lightsStatus(): Promise<LightsStatus>;
  turnLightsOff(off: boolean): Promise<void>;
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

/** Settings of the ambient light plugin. */
export interface AmbientSettings {
  display: number;
  rate: number;
  smoothing: number;
  saturation: number;
  keys: boolean;
}
