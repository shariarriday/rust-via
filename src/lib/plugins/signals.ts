/** Settings of the signals plugin (src-tauri/src/plugins/signals.rs). */
export interface SignalSettings {
  flashes: number;
  keys: boolean;
}

export const DEFAULT_SIGNALS: SignalSettings = { flashes: 3, keys: true };

/** The colours that have names, as in signals.rs. */
export const SIGNAL_COLORS = [
  'red',
  'orange',
  'yellow',
  'green',
  'cyan',
  'blue',
  'purple',
  'pink',
  'white',
] as const;

/** Claude Code hooks that flash the lights when it is done or needs an answer. */
export function signalHooks(executable: string): string {
  const flash = (color: string) => [
    { hooks: [{ type: 'command', command: `"${executable}" --signal ${color}` }] },
  ];
  return JSON.stringify(
    { hooks: { Stop: flash('green'), Notification: flash('orange') } },
    null,
    2,
  );
}
