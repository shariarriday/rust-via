import { hsvToRgb, hexToRgb } from '$lib/utils/color';
import type { Color, Frame } from '$lib/lighting/strip';
import type { DisplayInfo } from '$lib/profiles/model';
import {
  NO_LIGHTS,
  SCREEN_LIGHT,
  type Beginning,
  type LightsStatus,
  type MusicSettings,
  type PluginBackend,
  type PluginFolder,
  type PluginStatus,
  type ScreenLight,
  TRIAL_MS,
} from './model';
import { lightsKeys } from './visible';
import { DEFAULT_QUIET, type QuietSettings } from '$lib/lighting/quiet';
import type { Field } from './fields';
import { DEFAULT_LANGUAGE, type LanguageReadings } from './language';
import { DEFAULT_MICROPHONE } from './microphone';
import { DEFAULT_NOTIFICATIONS, type NotificationReadings } from './notifications';
import { DEFAULT_PROGRESS, progressFrame, type Activity, type ProgressSettings } from './progress';
import { DEFAULT_SIGNALS } from './signals';
import { DEFAULT_SYSTEM, systemFrame, type SystemSettings, type Vitals } from './system';
import { DEFAULT_TIMER, timerFrame, type TimerReadings, type TimerSettings } from './timer';
import {
  DEFAULT_USAGE,
  meters,
  sampleUsage,
  stripMeters,
  type UsageReadings,
  type UsageSettings,
} from './usage';

const COLORS = Array.from({ length: 8 }, (_, i) => i);

/** Shades a colour, given as 0-1. */
const shade = ([r, g, b]: Color, light: number): Color => [r * light, g * light, b * light];

const hue = (h: number): Color => {
  const { r, g, b } = hsvToRgb({ h: ((h % 256) + 256) % 256, s: 255, v: 255 });
  return [r, g, b];
};

function musicFrame({ rainbow, color, style }: MusicSettings, ms: number): Frame {
  const { r, g, b } = hexToRgb(color) ?? { r: 255, g: 255, b: 255 };
  const own: Color = [r, g, b];
  const beat = Math.exp(-((ms % 500) / 180));
  return {
    colors: COLORS.map((i) => {
      const band = Math.abs(Math.sin(ms / (230 + i * 37) + i)) * (1 - i * 0.07);
      const light = style === 'pulse' ? beat : style === 'level' ? Number(i / 8 < beat) : band;
      return shade(rainbow ? hue(i * 30) : own, light);
    }),
  };
}

const screenFrame = (ms: number): Frame => ({
  colors: COLORS.map((i) => shade(hue(12 + i * 9 + Math.sin(ms / 2500) * 25), 0.85)),
});

const SAMPLE_ACTIVITY: Activity = {
  tasks: [{ name: 'File Explorer', done: 0.42 }],
  media: { name: 'A song', done: 0.25 },
};
const SAMPLE_VITALS: Vitals = {
  cpu: { temperature: 64, load: 38 },
  gpu: { temperature: 47, load: 12 },
};

/** What each plugin would draw, made up from the clock instead of music or a screen. */
const DRAWINGS: Readonly<Record<string, (plugin: PluginStatus, ms: number) => Frame | null>> = {
  timer: ({ settings, readings }) =>
    timerFrame(settings as TimerSettings, readings as TimerReadings),
  progress: ({ settings, readings }) =>
    progressFrame(settings as ProgressSettings, readings as Activity),
  system: ({ settings, readings }) => systemFrame(settings as SystemSettings, readings as Vitals),
  usage: ({ settings, readings }) => ({
    meters: stripMeters(meters(settings as UsageSettings, readings as UsageReadings)),
  }),
  music: ({ settings }, ms) => musicFrame(settings as MusicSettings, ms),
  [SCREEN_LIGHT]: (_, ms) => screenFrame(ms),
};

const draw = (plugin: PluginStatus): Frame | null =>
  plugin.enabled ? (DRAWINGS[plugin.id]?.(plugin, performance.now()) ?? null) : null;

function builtin(
  id: string,
  name: string,
  description: string,
  settings: object,
  readings: object = {},
  fields: readonly Field[] = [],
): PluginStatus {
  return {
    id,
    name,
    description,
    program: null,
    fields,
    enabled: false,
    begun: false,
    settings,
    readings,
    problem: null,
    showing: false,
    onlyOnStrip: false,
  };
}

/** Plugins without a desktop app behind them, for trying their settings in the demo. */
export class DemoPlugins implements PluginBackend {
  private off = false;
  private quiet = DEFAULT_QUIET;
  private trial: { readonly id: string; readonly until: number } | null = null;

  private readonly listeners = new Set<(off: boolean) => void>();
  private list: PluginStatus[] = [
    builtin(
      'signals',
      'Signals',
      'Any script flashes the lights with one command: a build is done, a question waits.',
      DEFAULT_SIGNALS,
      { executable: 'rust-via' },
    ),
    builtin(
      'volume',
      'Volume',
      'The lights show the volume for a moment, whenever it changes.',
      { color: '#30ff90', mutedColor: '#ff2020', keys: true, row: false },
      {},
      [
        { key: 'color', label: 'Volume colour', type: 'color' },
        { key: 'mutedColor', label: 'Muted colour', type: 'color' },
        { key: 'keys', label: 'Light the keys too: brighter when louder', type: 'switch' },
        {
          key: 'row',
          label: 'Show it on the keys 1 to 0 (needs the firmware extension)',
          type: 'switch',
        },
      ],
    ),
    builtin(
      'microphone',
      'Microphone',
      'The lights turn red while a program listens to your microphone.',
      DEFAULT_MICROPHONE,
      { used: false, muted: false },
    ),
    builtin(
      'notifications',
      'Notifications',
      'The lights flash when a program wants your attention, until you look at it.',
      DEFAULT_NOTIFICATIONS,
      { recent: ['Discord.exe', 'OUTLOOK.EXE'], waiting: [] } satisfies NotificationReadings,
    ),
    builtin(
      'caps-lock',
      'Caps Lock',
      'The lights change colour while Caps Lock is on.',
      { color: '#ffffff', bar: true, keys: true, key: false },
      {},
      [
        { key: 'color', label: 'Colour', type: 'color' },
        { key: 'bar', label: 'Light the bar', type: 'switch' },
        { key: 'keys', label: 'Light all keys', type: 'switch' },
        {
          key: 'key',
          label: 'Light the Caps Lock key (needs the firmware extension)',
          type: 'switch',
        },
      ],
    ),
    builtin(
      'timer',
      'Focus timer',
      'The light bar drains while you work, then while you rest. Turning it on starts it.',
      DEFAULT_TIMER,
      { resting: false, left: 17 * 60 } satisfies TimerReadings,
    ),
    builtin(
      'breaks',
      'Break reminder',
      'The lights change colour when you have worked for long, until you have rested.',
      { work: 50, rest: 5, color: '#ff9000', keys: true },
      {},
      [
        {
          key: 'work',
          label: 'Remind me after',
          type: 'number',
          min: 10,
          max: 180,
          step: 5,
          unit: ' min',
        },
        {
          key: 'rest',
          label: 'A rest takes',
          type: 'number',
          min: 2,
          max: 60,
          step: 1,
          unit: ' min',
        },
        { key: 'color', label: 'Colour', type: 'color' },
        { key: 'keys', label: 'Light the keys too', type: 'switch' },
      ],
    ),
    builtin(
      'progress',
      'Progress',
      'The light bar fills up with copies, downloads, and the song or film that plays.',
      DEFAULT_PROGRESS,
      SAMPLE_ACTIVITY,
    ),
    builtin(
      'usage',
      'Claude and Codex limits',
      'The light bar fills up as you use your Claude and Codex limits.',
      DEFAULT_USAGE,
      sampleUsage(),
    ),
    builtin('music', 'Music light', 'The light bar moves with the sound your computer plays.', {
      style: 'spectrum',
      rainbow: true,
      color: '#7c4dff',
      sensitivity: 100,
      smoothing: 70,
      keys: false,
    } satisfies MusicSettings),
    builtin(
      'system',
      'System monitor',
      'The lights change colour with the temperature or load of your processor and graphics card.',
      DEFAULT_SYSTEM,
      SAMPLE_VITALS,
    ),
    builtin(
      'language',
      'Keyboard language',
      'The lights have a colour for each language you type in.',
      DEFAULT_LANGUAGE,
      { now: { code: 'en-US', name: 'English (United States)' } } satisfies LanguageReadings,
    ),
    builtin(
      SCREEN_LIGHT,
      'Screen light',
      'The light bar shows the colours along the bottom of your screen.',
      {
        display: 0,
        mode: 'vivid',
        rate: 20,
        smoothing: 60,
        saturation: 130,
        followBrightness: false,
        keys: false,
      } satisfies ScreenLight,
    ),
  ];

  async plugins(): Promise<PluginStatus[]> {
    return structuredClone(
      this.list.map((plugin) => ({ ...plugin, showing: draw(plugin) !== null })),
    );
  }

  async configurePlugin(id: string, settings: object): Promise<void> {
    this.change(id, { settings: structuredClone(settings) });
  }

  async enablePlugin(id: string, enabled: boolean, begun?: boolean | null): Promise<void> {
    this.change(id, { enabled, ...((enabled || begun) && { begun: true }) });
  }

  async turnOnPlugin(id: string): Promise<Beginning> {
    const plugin = this.list.find((one) => one.id === id);
    const first = !plugin?.begun;
    const settings = plugin?.settings ?? {};
    const noBar = (await this.lightsStatus()).strip === 'unsupported';
    const lights = first && noBar && lightsKeys(settings) === false;
    if (lights) this.change(id, { settings: { ...settings, keys: true } });
    await this.enablePlugin(id, true);
    return { first, lightsKeys: lights };
  }

  async orderPlugins(ids: readonly string[]): Promise<void> {
    const rest = this.list.filter(({ id }) => !ids.includes(id));
    this.list = [...ids.flatMap((id) => this.list.filter((plugin) => plugin.id === id)), ...rest];
  }

  async pluginsFolder(): Promise<PluginFolder | null> {
    return null;
  }

  async sendSignal(_words: readonly string[]): Promise<void> {}

  async showPlugin(id: string): Promise<boolean> {
    this.trial = { id, until: performance.now() + TRIAL_MS };
    return this.list.some((plugin) => plugin.id === id && draw(plugin) !== null);
  }

  async quietLights(): Promise<QuietSettings> {
    return { ...this.quiet };
  }

  async configureQuietLights(settings: QuietSettings): Promise<void> {
    this.quiet = settings;
  }

  async lightsStatus(): Promise<LightsStatus> {
    if (this.off) return { ...NO_LIGHTS, off: true, strip: 'ready' };
    const tried = this.trial && performance.now() < this.trial.until ? this.trial.id : null;
    const first = this.list.filter(({ id }) => id === tried);
    const showing = [...first, ...this.list].flatMap((plugin) => {
      const frame = draw(plugin);
      return frame ? [{ plugin, frame }] : [];
    });
    const keysOwner = showing.find(({ plugin }) => lightsKeys(plugin.settings))?.plugin.id ?? null;
    const lights: LightsStatus = { ...NO_LIGHTS, own: true, strip: 'ready', keysOwner };
    const [owner] = showing;
    if (!owner) return lights;
    return { ...lights, strip: 'showing', owner: owner.plugin.id, frame: owner.frame };
  }

  async turnLightsOff(off: boolean): Promise<void> {
    this.off = off;
    for (const listener of this.listeners) listener(off);
  }

  async onLightsOff(listener: (off: boolean) => void): Promise<() => void> {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  async screenDisplays(): Promise<DisplayInfo[]> {
    return [{ name: 'Demo display', width: 2560, height: 1440, primary: true }];
  }

  private change(id: string, change: Partial<PluginStatus>): void {
    this.list = this.list.map((plugin) => (plugin.id === id ? { ...plugin, ...change } : plugin));
  }
}
