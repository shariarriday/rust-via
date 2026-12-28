import { untrack } from 'svelte';
import type { Cause, RestorePoint } from '$lib/backup/history';
import {
  findLost,
  fingerprint,
  looksReset,
  readDefaults,
  type Contents,
  type Defaults,
  type Lost,
} from '$lib/backup/reset';
import { packLayoutOptions, unpackLayoutOptions } from '$lib/definition/layout-options';
import { vendorProductId } from '$lib/definition/types';
import type { Native } from '$lib/native';
import type { DeviceInfo } from '$lib/services/keyboard-service';
import { errorMessage } from '$lib/utils/async';
import type { KeyboardController } from './keyboard-controller.svelte';
import type { RestorePointsStore } from './restore-points.svelte';
import type { ToastStore } from './toasts.svelte';

/** What is remembered of the keyboards, by vendor and product id. */
const MEMORY = 'rust-via.keyboards';

/** What is remembered of a keyboard, to notice a reset that nobody asked for. */
interface Memory {
  /** The fingerprint of its keys and macros, when the app last saw them. */
  readonly seen: string;
  /** Its keymap when the app first saw it, or after a reset in the app, by layer. */
  readonly first: readonly (readonly string[])[];
  /** When that reset was: `first` is the firmware's own then, and older copies are not wanted. */
  readonly resetAt?: number;
  /** The user has just reset it here. */
  readonly resetHere?: boolean;
  /** The restore point that was offered, while the user has not answered. */
  readonly asked?: number;
  /** Putting that one back has begun, and come to the keys or to the macros. */
  readonly writing?: 'keys' | 'macros';
  /** What was there before the user kept a keymap that looked reset. */
  readonly before?: string;
  /** When the user did so, or when another serial number came: older copies are not wanted. */
  readonly keptAt?: number;
  readonly serial?: string;
  /** Serial numbers it had before: of another keyboard, or of this one with older firmware. */
  readonly formerly?: readonly string[];
  /** There is more than one of this model, so what is missing may be on the other one. */
  readonly several?: boolean;
}

export interface Offer {
  readonly point: RestorePoint;
  readonly copy: Contents;
  readonly lost: Lost;
  /** The user wanted it back, but that did not come to its end. */
  readonly cutOff: boolean;
}

interface Deps {
  readonly controller: KeyboardController;
  readonly native: Pick<Native, 'keyboard' | 'keyboards' | 'restorePoints' | 'readRestorePoint'>;
  readonly restorePoints: Pick<RestorePointsStore, 'before'>;
  readonly toasts: ToastStore;
  readonly storage: Pick<Storage, 'getItem' | 'setItem'> | null;
}

/** Notices that a keyboard has lost its keymap and macros, and offers the latest copy. */
export class LostKeysStore {
  offer = $state.raw<Offer | null>(null);
  busy = $state(false);
  /** The connection that was looked at. */
  private looked: DeviceInfo | null = null;
  /** The fingerprint of what could not be looked at, as the copies could not be read. */
  private unread: string | null = null;
  /** Macros as they were read when a write was cut off. They may look whole and not be. */
  private doubted: Contents['macros'] = null;

  constructor(private readonly deps: Deps) {}

  /** The copies that may still be put back. */
  get needed(): number[] {
    return Object.values(this.memories()).flatMap((memory) => memory?.asked ?? []);
  }

  /** To be called when the keyboard, its keys or its macros have changed. */
  async follow(): Promise<void> {
    const { info } = this.deps.controller;
    const { now, busy } = this;
    if (busy) return;
    const isNew = info !== this.looked;
    this.looked = info;
    if (!now) {
      this.offer = null;
      return;
    }
    const print = fingerprint(now);
    if (isNew || (this.unread !== null && this.unread !== print)) {
      // Until the look has worked, nothing counts as seen. It is taken again with the next
      // change, or when the keyboard connects again.
      this.unread = print;
      const look = async () => {
        await this.look(now);
        this.unread = null;
      };
      await this.hold(look).catch(() => undefined);
    } else if (this.unread === null) untrack(() => this.edited(now));
  }

  /** Makes a change that a restore point was kept for. A reset made here is no surprise. */
  readonly around = (cause: Cause, change: () => Promise<void>): Promise<void> => {
    if (cause === 'restore' || !this.now) return change();
    return this.hold(async () => {
      const { controller } = this.deps;
      // The keyboard may be gone for a moment, and come back reset.
      this.remember({ resetHere: true });
      try {
        await change();
      } catch (error) {
        if (controller.ready) this.remember({ resetHere: false });
        throw error;
      }
      if (this.now) this.learn(this.now);
    });
  };

  putBack(): Promise<void> {
    return this.hold(async () => {
      const { controller, restorePoints, toasts } = this.deps;
      const { offer } = this;
      const { info, definition } = controller;
      if (!offer || !definition) return;
      const { keys, macros, layoutOptions } = offer.lost;
      const check = () => {
        if (controller.info !== info) throw new Error('the keyboard was unplugged or replaced.');
      };
      const write = async () => {
        check();
        // It may be cut off at any moment, and the app may quit.
        this.remember({ writing: this.recall()?.writing ?? 'keys' });
        await controller.setKeys(keys);
        check();
        if (macros) {
          this.remember({ writing: 'macros' });
          this.doubted = controller.macros;
          await controller.saveMacros(macros);
          check();
        }
        if (layoutOptions !== null) {
          const selected = unpackLayoutOptions(layoutOptions, definition.layoutOptions);
          await controller.setLayoutOptions(selected);
        }
        // The controller tells about keys that the keyboard refused.
        const { now } = this;
        if (!now || this.missing(offer.copy, now)) return;
        this.settle(now);
        toasts.push('success', 'Your keymap is back.');
      };
      try {
        await restorePoints.before('restore', write, offer.point.id);
      } catch (error) {
        toasts.push('error', `Could not put it back: ${errorMessage(error)}`);
      }
    });
  }

  /** It is meant to be like this, or it is another keyboard. */
  keep(): void {
    const { now } = this;
    if (now) this.settle(now, { before: this.recall()?.seen, keptAt: Date.now() });
  }

  /** What is on the user's keyboard. The demo's is nobody's. */
  private get now(): Contents | null {
    const { ready, isDemo, definition, keymap, macros, layoutOptions } = this.deps.controller;
    if (!ready || isDemo || !definition) return null;
    const options = definition.layoutOptions;
    return {
      layers: $state.snapshot(keymap),
      macros,
      layoutOptions: options.length ? packLayoutOptions(layoutOptions, options) : null,
    };
  }

  private async hold(task: () => Promise<void>): Promise<void> {
    this.busy = true;
    try {
      await task();
    } finally {
      this.busy = false;
    }
  }

  /** Looks at a keyboard that was just connected. */
  private async look(now: Contents): Promise<void> {
    const { controller, native } = this.deps;
    const { info, definition } = controller;
    const [plugged, all] = await Promise.all([native.keyboard(), native.keyboards()]);
    if (controller.info !== info) return;
    const print = fingerprint(now);
    const { layers: first } = controller.exportBackup();
    if (!this.recall()) this.settle(now, { first });
    const memory = this.recall();
    if (!memory) return;

    const serial = plugged?.serial ?? undefined;
    const twins = all.filter(
      ({ vendorId, productId }) =>
        vendorId === definition?.vendorId && productId === definition.productId,
    );
    const { writing, formerly = [] } = memory;
    const isSame = print === memory.seen && !writing;
    // The user kept another keymap since, so this one is on another keyboard.
    const isBack = print === memory.before && !isSame && !writing;
    const isFormer = serial !== undefined && formerly.includes(serial);
    if (memory.several || twins.length > 1 || isFormer || isBack) {
      return this.settle(now, { several: true });
    }
    if (serial && memory.serial && serial !== memory.serial) {
      // Another keyboard, or other firmware: nobody can tell, so it starts afresh.
      const started = { first, resetAt: undefined, keptAt: Date.now(), before: undefined };
      return this.settle(now, { ...started, serial, formerly: [...formerly, memory.serial] });
    }
    this.remember({ serial: serial ?? memory.serial });
    if (isSame) return this.settle(now, { resetHere: false });
    if (memory.resetHere) return this.learn(now);
    if (writing === 'macros') this.doubted = now.macros;

    const offer = await this.find(now, memory);
    if (controller.info !== info) return;
    if (!offer) return this.settle(now);
    this.remember({ asked: offer.point.id });
    this.offer = offer;
  }

  /** The copy of how the keyboard was, if it looks reset since then. */
  private async find(now: Contents, memory: Memory): Promise<Offer | null> {
    const { controller, native } = this.deps;
    const { asked, seen, resetAt = 0, keptAt = 0, writing } = memory;
    const name = controller.definition?.name;
    const points = await native.restorePoints();
    for (const point of points) {
      if (asked ? point.id !== asked : point.keyboard !== name) continue;
      const copy = await this.read(point);
      if (!copy) continue;
      if (!asked) {
        const print = fingerprint(copy);
        // There may already be a copy of the keymap that was reset.
        if (print === fingerprint(now)) continue;
        // What the user has reset or turned down is to stay away, unless they went back to it.
        if (point.id < Math.max(resetAt, keptAt) && print !== seen) continue;
        if (!looksReset(copy, now, this.likely)) return null;
      }
      const lost = this.missing(copy, now);
      return lost && { point, copy, lost, cutOff: writing !== undefined };
    }
    return null;
  }

  private async read(point: RestorePoint): Promise<Contents | null> {
    const json = await this.deps.native.readRestorePoint(point.id);
    try {
      return this.deps.controller.readBackup(json).contents;
    } catch {
      return null;
    }
  }

  /** The keys or macros were changed, here in the app. */
  private edited(now: Contents): void {
    const { offer } = this;
    const lost = offer && this.missing(offer.copy, now);
    const cutOff = this.recall()?.writing !== undefined;
    if (offer && lost) this.offer = { ...offer, lost, cutOff };
    else this.settle(now);
  }

  private missing(copy: Contents, now: Contents): Lost | null {
    // The firmware plays none at all when the end of the write is missing.
    const macros = now.macros === this.doubted ? null : now.macros;
    const cutOff = this.recall()?.writing === 'macros';
    return findLost(copy, { ...now, macros }, this.known, cutOff);
  }

  /** The firmware's own keymap, as far as anybody can tell for sure. */
  private get known(): Defaults {
    const { model } = this.deps.controller;
    const memory = this.recall();
    return this.defaults(memory?.resetAt ? memory.first : model.defaultKeymap);
  }

  /** The same, and elsewhere what was there when the app first saw the keyboard. */
  private get likely(): Defaults {
    const { known } = this;
    return this.defaults(this.recall()?.first ?? []).map((rows, layer) =>
      rows.map((codes, row) => codes.map((code, col) => known[layer]?.[row]?.[col] ?? code)),
    );
  }

  private defaults(names: readonly (readonly string[])[]): Defaults {
    const { codec, definition } = this.deps.controller;
    return codec && definition ? readDefaults(names, codec, definition.matrix.cols) : [];
  }

  /** The keyboard was reset here, so this is what its firmware comes with. */
  private learn(now: Contents): void {
    this.looked = this.deps.controller.info;
    const first = this.deps.controller.exportBackup().layers;
    this.settle(now, { first, resetAt: Date.now(), resetHere: false });
  }

  /** Nothing is open: from now on, this is how the keyboard is. */
  private settle(now: Contents, change: Partial<Memory> = {}): void {
    this.offer = null;
    this.unread = null;
    this.doubted = null;
    this.remember({ ...change, seen: fingerprint(now), asked: undefined, writing: undefined });
  }

  private get key(): string {
    const { vendorId = 0, productId = 0 } = this.deps.controller.definition ?? {};
    return vendorProductId(vendorId, productId).toString(16);
  }

  private recall(): Memory | null {
    return this.memories()[this.key] ?? null;
  }

  private remember(change: Partial<Memory>): void {
    const all = this.memories();
    const memory: Memory = { ...(all[this.key] ?? { seen: '', first: [] }), ...change };
    this.deps.storage?.setItem(MEMORY, JSON.stringify({ ...all, [this.key]: memory }));
  }

  private memories(): Record<string, Memory> {
    try {
      const all: unknown = JSON.parse(this.deps.storage?.getItem(MEMORY) ?? '{}');
      return typeof all === 'object' && all ? (all as Record<string, Memory>) : {};
    } catch {
      return {};
    }
  }
}
