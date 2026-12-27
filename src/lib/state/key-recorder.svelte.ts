import { keyFromEvent, triggerFromEvent } from '$lib/profiles/model';

/** Records the next key or shortcut, or two keys held together, such as `CAPS+T`. */
export class KeyRecorder {
  recording = $state(false);
  /** The key that is down: with the next one it makes a pair. */
  private held: { code: string; name: string } | null = null;

  /** `heard` is called for the first key, and again when a second one makes it a pair. */
  constructor(private readonly heard: (trigger: string) => void) {}

  start = (): void => {
    this.recording = true;
    this.held = null;
  };

  stop = (): void => {
    this.recording = false;
  };

  onkeydown = (event: KeyboardEvent): void => {
    if (!this.recording) return;
    // Esc cancels and Tab moves on, as everywhere else.
    if (!this.held && (event.key === 'Escape' || event.key === 'Tab')) return this.stop();
    event.preventDefault();
    const name = keyFromEvent(event);
    if (!name || event.code === this.held?.code) return;
    this.heard(triggerFromEvent(event, this.held?.name) ?? '');
    if (this.held) this.stop();
    else this.held = { code: event.code, name };
  };

  /** Without another key it was all. */
  onkeyup = (event: KeyboardEvent): void => {
    // On a button, letting go of Space would press it.
    if (this.recording) event.preventDefault();
    if (event.code === this.held?.code) this.stop();
  };
}
