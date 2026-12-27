import type { Color, Frame } from '$lib/lighting/strip';
import { hexToRgb } from '$lib/utils/color';

/** Settings of the focus timer (src-tauri/src/plugins/timer.rs). */
export interface TimerSettings {
  /** Minutes to work, and to rest. */
  work: number;
  rest: number;
  workColor: string;
  restColor: string;
  keys: boolean;
  row: boolean;
}

export interface TimerReadings {
  readonly resting: boolean;
  /** Seconds. */
  readonly left: number;
}

export const DEFAULT_TIMER: TimerSettings = {
  work: 25,
  rest: 5,
  workColor: '#ff5a00',
  restColor: '#00c8ff',
  keys: false,
  row: false,
};

/** Such as `Work · 24:59 left`. */
export function describeTimer({ resting, left }: TimerReadings): string {
  const seconds = String(left % 60).padStart(2, '0');
  return `${resting ? 'Rest' : 'Work'} · ${Math.floor(left / 60)}:${seconds} left`;
}

/** What the plugin draws on the light bar. */
export function timerFrame(settings: TimerSettings, { resting, left }: TimerReadings): Frame {
  const [minutes, hex] = resting
    ? [settings.rest, settings.restColor]
    : [settings.work, settings.workColor];
  const { r, g, b } = hexToRgb(hex) ?? { r: 0, g: 0, b: 0 };
  const color: Color = [r, g, b];
  return { meters: [{ fill: Math.min(100, Math.ceil((left / (minutes * 60)) * 100)), color }] };
}
