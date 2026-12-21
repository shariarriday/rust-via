import {
  DEFAULT_USAGE,
  meters,
  sampleUsage,
  type UsageSettings,
  type UsageStatus,
} from '$lib/lighting/usage';
import type { Native } from '$lib/native';
import { errorMessage } from '$lib/utils/async';

export class UsageStore {
  settings = $state<UsageSettings>(structuredClone(DEFAULT_USAGE));
  status = $state.raw<UsageStatus | null>(null);
  saving = $state(false);
  error = $state('');
  private saved = $state(JSON.stringify(DEFAULT_USAGE));
  readonly dirty = $derived(this.saved !== JSON.stringify(this.settings));
  readonly parts = $derived(this.status ? meters(this.settings, this.status.readings) : []);
  readonly valid = $derived(
    Number.isInteger(this.settings.warning) &&
      Number.isInteger(this.settings.critical) &&
      this.settings.warning >= 1 &&
      this.settings.critical <= 100 &&
      this.settings.warning < this.settings.critical,
  );

  constructor(private readonly native: Native | null) {
    if (!native) this.status = sampleUsage();
  }

  // Read status only while the Lighting tab is open. The service owns the monitor.
  watch(): () => void {
    const native = this.native;
    if (!native) return () => undefined;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      try {
        const next = await native.usageStatus();
        if (stopped) return;
        if (!this.status) {
          this.settings = structuredClone(next.settings);
          this.saved = JSON.stringify(next.settings);
          this.error = '';
        }
        this.status = next;
      } catch (error) {
        if (!stopped) this.error = errorMessage(error);
      }
      if (!stopped) timer = setTimeout(() => void poll(), 1000);
    };
    void poll();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }

  revert() {
    this.settings = JSON.parse(this.saved) as UsageSettings;
    this.error = '';
  }

  async save() {
    if (!this.valid || this.saving || !this.status) return;
    this.saving = true;
    this.error = '';
    const next = $state.snapshot(this.settings);
    try {
      await this.native?.saveUsage(next);
      this.saved = JSON.stringify(next);
    } catch (error) {
      this.error = errorMessage(error);
    } finally {
      this.saving = false;
    }
  }
}
