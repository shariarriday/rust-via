import { SvelteMap } from 'svelte/reactivity';
import type { QuietSettings } from '$lib/lighting/quiet';
import {
  NO_LIGHTS,
  type Beginning,
  type PluginBackend,
  type PluginFolder,
  type PluginStatus,
} from '$lib/plugins/model';
import type { DisplayInfo } from '$lib/profiles/model';
import { errorMessage, sleep } from '$lib/utils/async';

const STATUS_MS = 1000;
/** Often enough for a preview to move with the light bar. */
const FRAME_MS = 100;
/** How often to ask a plugin that has just begun whether it has something to show. */
const FIRST_TRIES = 10;

/** The plugins and the lights they draw on. */
export class PluginsStore {
  plugins = $state.raw<readonly PluginStatus[]>([]);
  lights = $state.raw(NO_LIGHTS);
  folder = $state.raw<PluginFolder | null>(null);
  displays = $state.raw<readonly DisplayInfo[]>([]);
  displaysProblem = $state('');
  problem = $state('');
  /** Settings being typed that are not right yet, by plugin, for when its tab is back. */
  readonly unfinished = new SvelteMap<string, string>();
  /** Counts switches, so that a status read before one cannot undo it. */
  private switches = 0;
  /** Counts refreshes, and which one is shown: an older one may end after it. */
  private asked = 0;
  private shown = 0;

  constructor(private readonly backend: PluginBackend) {}

  /** The plugin that draws on the light bar now. */
  get owner(): PluginStatus | undefined {
    return this.plugins.find(({ id }) => id === this.lights.owner);
  }

  /** Follows the lights going off and on. Resolves to a function that stops it. */
  async load(): Promise<() => void> {
    const stop = await this.backend.onLightsOff((off) => this.switched(off));
    await this.refresh();
    return stop;
  }

  async refresh(): Promise<void> {
    const asked = ++this.asked;
    try {
      const [plugins, folder] = await Promise.all([
        this.backend.plugins(),
        this.backend.pluginsFolder(),
        this.readLights(),
      ]);
      if (asked < this.shown) return;
      this.shown = asked;
      [this.plugins, this.folder] = [plugins, folder];
      this.problem = '';
    } catch (error) {
      this.problem = errorMessage(error);
    }
  }

  /** Keeps everything up to date while it is on screen. Returns a function that stops it. */
  watch(): () => void {
    let stopped = false;
    const follow = async () => {
      let refreshedAt = -Infinity;
      while (!stopped) {
        if (performance.now() - refreshedAt >= STATUS_MS) {
          refreshedAt = performance.now();
          await this.refresh();
        } else {
          await this.readLights().catch(() => {});
        }
        await sleep(this.lights.frame ? FRAME_MS : STATUS_MS);
      }
    };
    void follow();
    return () => (stopped = true);
  }

  /** What only the settings of plugins need. */
  async loadDetails(): Promise<void> {
    try {
      this.displays = await this.backend.screenDisplays();
      this.displaysProblem = '';
    } catch (error) {
      this.displays = [];
      this.displaysProblem = errorMessage(error);
    }
  }

  /** Turns a plugin on or off, and tells whether it is on for the first time. */
  async enable(id: string, enabled: boolean): Promise<Beginning> {
    let beginning: Beginning = { first: false, lightsKeys: false };
    if (enabled) beginning = await this.backend.turnOnPlugin(id);
    else await this.backend.enablePlugin(id, false);
    await this.refresh();
    return beginning;
  }

  async configure(id: string, settings: object): Promise<void> {
    await this.backend.configurePlugin(id, settings);
    await this.refresh();
  }

  /** The plugin that goes just before (-1) or after (1) this one, of those that are on. */
  beside(id: string, by: -1 | 1): string | undefined {
    const on = this.plugins.filter((plugin) => plugin.enabled || plugin.id === id);
    return on[on.findIndex((plugin) => plugin.id === id) + by]?.id;
  }

  /** Has a plugin go before (-1) or after (1) the one beside it. The first get the lights first. */
  async move(id: string, by: -1 | 1): Promise<void> {
    const other = this.beside(id, by);
    if (other === undefined) return;
    const ids = this.plugins.map((plugin) => plugin.id).filter((one) => one !== id);
    ids.splice(ids.indexOf(other) + (by > 0 ? 1 : 0), 0, id);
    await this.backend.orderPlugins(ids);
    await this.refresh();
  }

  async turnOff(off: boolean): Promise<void> {
    await this.backend.turnLightsOff(off);
    this.switched(off);
  }

  /** Flashes the lights, as `rust-via --signal` does. */
  signal(words: readonly string[]): Promise<void> {
    return this.backend.sendSignal(words);
  }

  /**
   * Lets a plugin show for a moment. Resolves to whether it has anything to show now. One that
   * has just `begun` gets a second to find out.
   */
  async show(id: string, begun = false): Promise<boolean> {
    for (let left = begun ? FIRST_TRIES : 1; left > 0; left--) {
      if (await this.backend.showPlugin(id)) return true;
      if (left > 1) await sleep(FRAME_MS);
    }
    return false;
  }

  /** When the lights go out or dim by themselves. */
  quiet(): Promise<QuietSettings> {
    return this.backend.quietLights();
  }

  setQuiet(settings: QuietSettings): Promise<void> {
    return this.backend.configureQuietLights(settings);
  }

  private switched(off: boolean): void {
    this.switches++;
    this.lights = { ...this.lights, off };
  }

  private async readLights(): Promise<void> {
    const { switches } = this;
    const lights = await this.backend.lightsStatus();
    if (switches === this.switches) this.lights = lights;
  }
}
