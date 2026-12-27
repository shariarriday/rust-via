/** Settings of the microphone plugin (src-tauri/src/plugins/microphone.rs). */
export interface MicrophoneSettings {
  color: string;
  /** Also show when a program listens while the microphone is muted. */
  muted: boolean;
  mutedColor: string;
  keys: boolean;
}

export interface MicrophoneReadings {
  readonly used: boolean;
  readonly muted: boolean;
}

export const DEFAULT_MICROPHONE: MicrophoneSettings = {
  color: '#ff0000',
  muted: true,
  mutedColor: '#ff9000',
  keys: true,
};

export function describeMicrophone({ used, muted }: MicrophoneReadings): string {
  if (!used) return `No program listens${muted ? ', and it is muted' : ''}.`;
  return muted ? 'A program listens, but the microphone is muted.' : 'A program listens to you.';
}
