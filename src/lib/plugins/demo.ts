import { hsvToRgb, hexToRgb } from '$lib/utils/color';
import type { Color, Frame } from '$lib/lighting/strip';
import type { DisplayInfo } from '$lib/profiles/model';
import {
  NO_LIGHTS,
  type AmbientSettings,
  type LightsStatus,
  type MusicSettings,
  type PluginBackend,
  type PluginStatus,
} from './model';
import { DEFAULT_PROGRESS, progressFrame, type Activity, type ProgressSettings } from './progress';
import { DEFAULT_SYSTEM, systemFrame, type SystemSettings, type Vitals } from './system';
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

const ambientFrame = (_: AmbientSettings, ms: number): Frame => ({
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
  progress: ({ settings, readings }) =>
    progressFrame(settings as ProgressSettings, readings as Activity),
  system: ({ settings, readings }) => systemFrame(settings as SystemSettings, readings as Vitals),
  usage: ({ settings, readings }) => ({
    meters: stripMeters(meters(settings as UsageSettings, readings as UsageReadings)),
  }),
  music: ({ settings }, ms) => musicFrame(settings as MusicSettings, ms),
  ambient: ({ settings }, ms) => ambientFrame(settings as AmbientSettings, ms),
};

function builtin(
  id: string,
  name: string,
  description: string,
  settings: object,
  readings: object = {},
): PluginStatus {
  return {
    id,
    name,
    description,
    program: null,
    enabled: false,
    settings,
    readings,
    problem: null,
  };
}

/** Plugins without a desktop app behind them, for trying their settings in the demo. */
export class DemoPlugins implements PluginBackend {
  private off = false;
  private readonly listeners = new Set<(off: boolean) => void>();
  private list: PluginStatus[] = [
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
      'ambient',
      'Ambient screen light',
      'The light bar shows the colours along the bottom of your screen.',
      {
        display: 0,
        rate: 20,
        smoothing: 60,
        saturation: 130,
        keys: false,
      } satisfies AmbientSettings,
    ),
  ];

  async plugins(): Promise<PluginStatus[]> {
    return structuredClone(this.list);
  }

  async configurePlugin(id: string, settings: object): Promise<void> {
    this.change(id, { settings: structuredClone(settings) });
  }

  async enablePlugin(id: string, enabled: boolean): Promise<void> {
    this.change(id, { enabled });
  }

  async orderPlugins(ids: readonly string[]): Promise<void> {
    this.list = ids.flatMap((id) => this.list.filter((plugin) => plugin.id === id));
  }

  async pluginsFolder(): Promise<string | null> {
    return null;
  }

  async lightsStatus(): Promise<LightsStatus> {
    if (this.off) return { ...NO_LIGHTS, off: true, strip: 'ready' };
    for (const plugin of this.list.filter(({ enabled }) => enabled)) {
      const frame = DRAWINGS[plugin.id]?.(plugin, performance.now());
      if (frame) return { ...NO_LIGHTS, strip: 'showing', owner: plugin.id, frame };
    }
    return { ...NO_LIGHTS, strip: 'ready' };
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
