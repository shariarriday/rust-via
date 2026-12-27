/** When the lights go out or dim by themselves (src-tauri/src/lighting/quiet.rs). */
export interface QuietSettings {
  /** Lights out while the computer is locked or its screen is off. */
  locked: boolean;
  /** Lights out after this many minutes without a key or the mouse; 0 is never. */
  idle: number;
  /** Dimmer lights from one time of day to another, such as `22:30`. */
  night: boolean;
  from: string;
  to: string;
  /** Percent of the usual brightness at night. */
  brightness: number;
}

export const DEFAULT_QUIET: QuietSettings = {
  locked: false,
  idle: 0,
  night: false,
  from: '22:00',
  to: '07:00',
  brightness: 30,
};
