/** Settings of the notifications plugin (src-tauri/src/plugins/notifications.rs). */
export interface NotificationSettings {
  apps: { app: string; color: string }[];
  /** Also show programs that are not in the list, in this colour. */
  others: boolean;
  color: string;
  flashes: number;
  /** Keep the light on until the program comes to the front. */
  stay: boolean;
  keys: boolean;
}

export interface NotificationReadings {
  /** Programs that wanted attention lately, the newest first. */
  readonly recent: readonly string[];
  /** Those that still do. */
  readonly waiting: readonly string[];
}

export const DEFAULT_NOTIFICATIONS: NotificationSettings = {
  apps: [],
  others: true,
  color: '#7c4dff',
  flashes: 3,
  stay: true,
  keys: true,
};

export function describeWaiting({ waiting }: NotificationReadings): string {
  if (!waiting.length) return 'Nothing waits for you.';
  return `${waiting.join(', ')} ${waiting.length === 1 ? 'waits' : 'wait'} for you.`;
}
