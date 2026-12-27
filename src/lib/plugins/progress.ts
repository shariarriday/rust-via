import type { Color, Frame } from '$lib/lighting/strip';
import { hexToRgb } from '$lib/utils/color';

/** Settings of the progress plugin (src-tauri/src/plugins/progress.rs). */
export interface ProgressSettings {
  tasks: boolean;
  media: boolean;
  taskColor: string;
  mediaColor: string;
  keys: boolean;
  row: boolean;
}

export interface Underway {
  /** The program or the title. */
  readonly name: string;
  /** From 0 to 1; null while it cannot tell how far it is. */
  readonly done: number | null;
}

export interface Activity {
  readonly tasks: readonly Underway[];
  readonly media: Underway | null;
}

export const DEFAULT_PROGRESS: ProgressSettings = {
  tasks: true,
  media: true,
  taskColor: '#18d860',
  mediaColor: '#b040ff',
  keys: false,
  row: false,
};

/** As many as the light bar can show. */
const MOST = 2;

/** Such as `Chrome · 40%`. */
export const describe = ({ name, done }: Underway, unnamed: string): string =>
  `${name || unnamed} · ${done === null ? 'busy' : `${Math.round(done * 100)}%`}`;

/** What the plugin draws on the light bar, or null when nothing is under way. */
export function progressFrame(settings: ProgressSettings, activity: Activity): Frame | null {
  const color = (hex: string): Color => {
    const { r, g, b } = hexToRgb(hex) ?? { r: 0, g: 0, b: 0 };
    return [r, g, b];
  };
  const meter = ({ done }: Underway, hex: string) => ({
    fill: done === null ? null : Math.round(done * 100),
    color: color(hex),
  });
  const meters = [
    ...activity.tasks.map((task) => meter(task, settings.taskColor)),
    ...(activity.media ? [meter(activity.media, settings.mediaColor)] : []),
  ].slice(0, MOST);
  return meters.length ? { meters } : null;
}
