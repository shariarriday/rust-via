import type { AppBackend } from '$lib/app/model';
import type { Legends } from '$lib/keycodes/legends';

/** Remembers that the user wants the legends of a US keyboard. */
const CHOICE = 'rust-via.legends';

/** What the keys are drawn with: what they write on this computer, or on a US keyboard. */
export class LegendsStore {
  /** What they write here; null where the system does not tell. */
  layout = $state.raw<Legends | null>(null);
  /** The user would rather see a US keyboard. */
  us = $state(false);

  /** Without the desktop app nobody knows the layout. */
  constructor(
    private readonly native: Pick<AppBackend, 'keyLegends'> | null,
    private readonly storage: Storage | null,
  ) {}

  /** The legends to draw; null for those of a US keyboard. */
  readonly shown = (): Legends | null => (this.us ? null : this.layout);

  /** Looks again, as another layout may be in use by now. */
  readonly refresh = async (): Promise<void> => {
    // Another window may have changed it.
    if (this.storage) this.us = this.storage.getItem(CHOICE) === 'us';
    const layout = (await this.native?.keyLegends().catch(() => null)) ?? null;
    if (JSON.stringify(layout) !== JSON.stringify(this.layout)) this.layout = layout;
  };

  readonly useLayout = async (on: boolean): Promise<void> => {
    this.us = !on;
    if (on) this.storage?.removeItem(CHOICE);
    else this.storage?.setItem(CHOICE, 'us');
  };
}
