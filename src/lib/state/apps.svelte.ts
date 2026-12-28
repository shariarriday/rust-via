import type { ProfilesBackend } from '$lib/native';
import type { AppList, InstalledApp } from '$lib/profiles/apps';

/** For how long nobody asks again, in milliseconds. */
const FRESH = 60_000;

/** The apps of this computer. This window may stay for weeks, and others are installed. */
export class InstalledApps implements AppList {
  all = $state.raw<readonly InstalledApp[]>([]);
  private asked = -Infinity;
  private reading = Promise.resolve();

  constructor(private readonly native: Pick<ProfilesBackend, 'installedApps'>) {}

  /** Reads them, unless that was just done. It takes a moment, and may fail: any app can be typed. */
  readonly refresh = (): Promise<void> => {
    if (Date.now() - this.asked >= FRESH) {
      this.asked = Date.now();
      this.reading = this.read();
    }
    return this.reading;
  };

  private async read(): Promise<void> {
    this.all = await this.native.installedApps().catch(() => this.all);
  }
}
