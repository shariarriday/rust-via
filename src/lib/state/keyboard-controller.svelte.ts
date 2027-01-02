import {
  parseBackup,
  createBackup,
  type BackupContents,
  type LayoutBackupFile,
} from '$lib/backup/backup';
import type { DefinitionRegistry, DefinitionSource } from '$lib/definition/registry';
import { collectControls, type MenuControl } from '$lib/definition/menus';
import { packLayoutOptions, unpackLayoutOptions } from '$lib/definition/layout-options';
import { parseDefinition } from '$lib/definition/parse';
import { vendorProductId, type KeyboardDefinition } from '$lib/definition/types';
import { BAR_COMMAND, encodeBar, type LightBar } from '$lib/device/light-bar';
import type { KeyboardModel } from '$lib/device/model';
import { modelOf } from '$lib/device/models';
import { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { CommandChannel } from '$lib/hid/command-channel';
import type { RawHidDevice } from '$lib/hid/types';
import { keycodeNameForCode } from '$lib/keycodes/browser';
import { KeycodeCodec } from '$lib/keycodes/codec';
import type { Legends } from '$lib/keycodes/legends';
import { decodeMacroBuffer } from '$lib/macros/buffer';
import { Journal } from '$lib/macros/journal';
import { isCutOff } from '$lib/macros/memory';
import type { MacroAction } from '$lib/macros/types';
import { KeyboardService, type DeviceInfo } from '$lib/services/keyboard-service';
import { debounce, errorMessage, LatestValueQueue, type Debounced } from '$lib/utils/async';
import type { Rgb } from '$lib/utils/color';
import { ViaClient } from '$lib/via/client';
import type { Keymap } from '$lib/via/keymap';
import { Edits } from './edits.svelte';
import { MacroMemory, type MacroChange } from './macro-memory.svelte';
import type { ToastKind } from './toasts.svelte';

export type ConnectionState =
  | { readonly status: 'disconnected' }
  | { readonly status: 'connecting'; readonly message: string }
  | {
      readonly status: 'needs-definition';
      readonly vendorId: number;
      readonly productId: number;
      readonly productName: string;
    }
  | { readonly status: 'ready' }
  | { readonly status: 'error'; readonly message: string };

export interface ControllerDeps {
  readonly registry: DefinitionRegistry;
  readonly notify: (kind: ToastKind, message: string) => void;
  /** Delay before lighting changes are written to EEPROM. */
  readonly saveDelayMs?: number;
  /** What the keys write with the computer's layout, if they are to be drawn so. */
  readonly legends?: () => Legends | null;
  /** Remembers macros on their way to the keyboard, in case the app ends meanwhile. */
  readonly storage?: Pick<Storage, 'getItem' | 'setItem'> | null;
}

/** A key on a layer, and what it should send. */
export interface KeyChange {
  readonly layer: number;
  readonly row: number;
  readonly col: number;
  readonly keycode: number;
}

/** The keymap and the macros; null for macros that were cut off while they were written. */
interface Keys {
  readonly keymap: Keymap;
  readonly macros: MacroAction[][] | null;
}

/** What an edit has changed, as it was before. */
interface Step {
  readonly keys: readonly KeyChange[];
  readonly macros: readonly MacroChange[];
}

/** Where QMK keeps the lighting effect: of the underglow and of the keys. */
const EFFECTS = ['2,2', '3,2'];
/** The effect that shows one colour. */
const SOLID = 1;

const UNSAVED =
  'Your last lighting change is not saved on the keyboard: it was disconnected too soon.';

/**
 * Application state for one connected keyboard: connection lifecycle,
 * keymap, macros and custom-menu (lighting) values. UI components read the
 * reactive fields and call the methods; all device I/O goes through
 * {@link KeyboardService}.
 */
export class KeyboardController {
  connection = $state<ConnectionState>({ status: 'disconnected' });
  isDemo = $state(false);
  productName = $state('');
  definition = $state.raw<KeyboardDefinition | null>(null);
  definitionSource = $state<DefinitionSource | null>(null);
  info = $state.raw<DeviceInfo | null>(null);
  codec = $state.raw<KeycodeCodec | null>(null);
  keymap = $state<Keymap>([]);
  menuValues = $state<Record<string, number[]>>({});
  lightBar = $state.raw<LightBar | null>(null);
  unsupportedMenuIds = $state.raw<readonly string[]>([]);
  layoutOptions = $state.raw<number[]>([]);

  /** Edits of the keymap and of the macros. */
  private readonly steps = new Edits<Step>();
  /** The keyboard's macros, and what is being typed for them. */
  readonly macroMemory: MacroMemory;

  private device: RawHidDevice | null = null;
  private channel: CommandChannel | null = null;
  private service: KeyboardService | null = null;
  // Internal bookkeeping, deliberately not reactive.
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private readonly senders = new Map<string, LatestValueQueue<number[]>>();
  // eslint-disable-next-line svelte/prefer-svelte-reactivity
  private readonly saves = new Map<number, Debounced>();
  /** Counts lighting edits, to notice one made while reading. */
  private edits = 0;
  /** Whether the firmware can tell what its LEDs show. */
  private showsLeds = false;

  constructor(private readonly deps: ControllerDeps) {
    this.macroMemory = new MacroMemory(
      new Journal(deps.storage ?? null),
      (macros) => this.steps.note({ keys: [], macros }),
      deps.notify,
    );
  }

  get ready(): boolean {
    return this.connection.status === 'ready';
  }

  /** What the app knows about this keyboard beyond its definition. */
  readonly model: KeyboardModel = $derived(
    modelOf(this.definition?.vendorId ?? 0, this.definition?.productId ?? 0),
  );

  // ---- connection -----------------------------------------------------------

  async connect(device: RawHidDevice, options: { demo?: boolean } = {}): Promise<void> {
    await this.disconnect();
    this.isDemo = options.demo ?? false;
    this.connection = { status: 'connecting', message: 'Opening the keyboard…' };
    try {
      await device.open();
      this.device = device;
      this.productName = device.productName;
      const found = this.deps.registry.find(device.vendorId, device.productId);
      if (!found) {
        this.connection = {
          status: 'needs-definition',
          vendorId: device.vendorId,
          productId: device.productId,
          productName: device.productName,
        };
        return;
      }
      await this.load(found.definition, found.source);
    } catch (error) {
      await this.teardown();
      this.connection = { status: 'error', message: connectErrorMessage(error) };
    }
  }

  /** Whether a keyboard waits for this definition. */
  isWaitingFor({ vendorId, productId }: KeyboardDefinition): boolean {
    const state = this.connection;
    return (
      state.status === 'needs-definition' &&
      state.vendorId === vendorId &&
      state.productId === productId
    );
  }

  /** Adds the VIA definition the waiting device needs, and continues connecting. */
  async provideDefinition(json: unknown): Promise<void> {
    const definition = parseDefinition(json);
    // Before it is kept: it would take the place of a built-in one from then on.
    if (!this.isWaitingFor(definition)) {
      throw new Error(`That definition is for ${definition.name}, not for the connected keyboard.`);
    }
    this.deps.registry.add(json);
    await this.loadOrLetGo(definition, 'user');
  }

  async disconnect(): Promise<void> {
    if (!this.device) {
      this.resetState();
      return;
    }
    await this.macroMemory.done();
    await this.flushPendingWrites().catch(() => undefined);
    await this.teardown();
    this.resetState();
  }

  /** Lets go of a keyboard that is gone, or `replaced` by another one in use. */
  async handleDeviceRemoved(native: unknown, { replaced = false } = {}): Promise<void> {
    if (!this.device?.matches(native)) return;
    const unsaved = [...this.saves.values()].some((save) => save.pending);
    const macros = this.macroMemory.close();
    await this.teardown();
    this.resetState();
    if (!replaced) this.deps.notify('info', 'The keyboard was disconnected.');
    if (unsaved) this.deps.notify('error', UNSAVED);
    if (macros) this.deps.notify('error', macros);
  }

  isConnectedTo(native: unknown): boolean {
    return this.device?.matches(native) ?? false;
  }

  // ---- keymap ---------------------------------------------------------------

  setKeycode(layer: number, row: number, col: number, keycode: number): Promise<void> {
    return this.setKeys([{ layer, row, col, keycode }]);
  }

  /** Changes keys in one step, which can be undone. */
  async setKeys(changes: readonly KeyChange[]): Promise<void> {
    const { before, done } = this.writeKeys(changes);
    if (before.length) this.steps.note({ keys: before, macros: [] });
    await done;
  }

  /** Makes a layer the same as another one. */
  async copyLayer(from: number, to: number): Promise<void> {
    const rows = this.keymap[from] ?? [];
    await this.setKeys(
      rows.flatMap((keys, row) => keys.map((keycode, col) => ({ layer: to, row, col, keycode }))),
    );
  }

  get canUndo(): boolean {
    return this.steps.canUndo || this.macroMemory.waits;
  }

  get canRedo(): boolean {
    return this.steps.canRedo && !this.macroMemory.waits;
  }

  /** For whoever offers to undo the last step. */
  onNextStep(passed: () => void): void {
    this.steps.onNext(passed);
  }

  /** Takes back the last step. Returns the macros that it was about. */
  undo = (): readonly number[] => this.travel('undo');
  redo = (): readonly number[] => this.travel('redo');

  private travel(way: 'undo' | 'redo'): readonly number[] {
    void this.macroMemory.done();
    let found: readonly number[] = [];
    try {
      this.steps[way]((step) => {
        const macros = this.macroMemory.put(step.macros);
        found = step.macros.map(({ index }) => index);
        return { keys: this.writeKeys(step.keys).before, macros };
      });
    } catch (error) {
      this.deps.notify('error', `Could not ${way} that: ${errorMessage(error)}`);
    }
    return found;
  }

  /**
   * Shows changes at once and queues them for the keyboard, so later ones cannot
   * overtake them. Returns what the keys were before.
   */
  private writeKeys(changes: readonly KeyChange[]) {
    const { client } = this.requireService();
    const line = ({ layer, row, col }: KeyChange) => {
      const keys = this.keymap[layer]?.[row];
      if (keys?.[col] === undefined) throw new RangeError('That key does not exist.');
      return keys;
    };
    const wanted = changes.filter((change) => line(change)[change.col] !== change.keycode);
    const before = wanted.map((change) => ({ ...change, keycode: line(change)[change.col]! }));
    const problems: unknown[] = [];
    const sent = wanted.map(async (change, i) => {
      const { layer, row, col, keycode } = change;
      const keys = line(change);
      keys[col] = keycode;
      try {
        await client.setKeycode(layer, row, col, keycode);
      } catch (error) {
        problems.push(error);
        // Unless it was changed again.
        if (keys[col] === keycode) keys[col] = before[i]!.keycode;
      }
    });
    const done = Promise.all(sent).then(() => {
      if (!problems.length) return;
      const what = problems.length === 1 ? 'the key' : `${problems.length} keys`;
      this.deps.notify('error', `Could not change ${what}: ${errorMessage(problems[0])}`);
    });
    return { before, done };
  }

  async resetKeymap(): Promise<void> {
    const service = this.requireService();
    await service.client.resetKeymap();
    this.steps.forget();
    this.keymap = await service.readKeymap(this.requireInfo().layerCount);
  }

  // ---- macros ---------------------------------------------------------------

  /** What the macros of the keyboard do. Edits are in here once they are on their way to it. */
  get macros(): MacroAction[][] {
    return this.macroMemory.all;
  }

  /**
   * Puts macros in the place of all there are, in one step, which can be undone.
   * @throws when the keyboard does not take them.
   */
  saveMacros(macros: MacroAction[][]): Promise<void> {
    return this.macroMemory.replace(macros, true);
  }

  // ---- custom menus / lighting ---------------------------------------------

  /**
   * Changes a menu value. The device is updated immediately (coalescing rapid
   * changes such as slider drags) and saved to EEPROM shortly after the last
   * change, to avoid wearing out the EEPROM.
   */
  setMenuValue(control: MenuControl, value: number[]): void {
    this.queueValue(control, value);
    this.menuValues[control.id] = value;
  }

  setLightBar(change: Partial<LightBar>): void {
    if (!this.lightBar) return;
    const next = { ...this.lightBar, ...change };
    if (
      next.mode === this.lightBar.mode &&
      next.brightness === this.lightBar.brightness &&
      next.music === this.lightBar.music
    )
      return;
    const bytes = encodeBar(next);
    this.queueValue({ label: 'light bar', command: BAR_COMMAND }, bytes);
    this.lightBar = next;
  }

  private queueValue(control: Pick<MenuControl, 'label' | 'command'>, value: number[]): void {
    this.edits += 1;
    const service = this.requireService();
    const key = control.command.join(',');
    const bar = key === BAR_COMMAND.join(',');
    let sender = this.senders.get(key);
    if (!sender) {
      sender = new LatestValueQueue(
        async (bytes) => {
          if (!bar || this.lightBar) await service.setMenuValue(control, bytes);
        },
        (error) => {
          if (bar && this.service === service) this.lightBar = null;
          this.deps.notify('error', `Could not apply ${control.label}: ${errorMessage(error)}`);
        },
      );
      this.senders.set(key, sender);
    }
    void sender.push(value);

    const channel = control.command[0] ?? 0;
    let save = this.saves.get(channel);
    if (!save) {
      save = debounce(async () => {
        await this.allSent();
        if (this.service !== service) return this.deps.notify('error', UNSAVED);
        if (bar && !this.lightBar) return;
        try {
          await service.saveMenuValues(control);
        } catch (error) {
          this.deps.notify('error', `Could not save lighting: ${errorMessage(error)}`);
        }
      }, this.deps.saveDelayMs ?? 600);
      this.saves.set(channel, save);
    }
    save();
  }

  /** Reads the menu values again, after anything but this window changed them. */
  async refreshMenuValues(): Promise<void> {
    const service = this.requireService();
    await this.flushPendingWrites();
    const menu = await service.readMenuValues();
    // Unless the keyboard changed meanwhile.
    if (this.service === service) {
      this.menuValues = menu.values;
      this.lightBar = menu.lightBar;
    }
  }

  /**
   * Takes on lighting that was changed with the keyboard's own keys, or by the
   * app's background services. Edits still on their way to the keyboard win.
   */
  async followMenuValues(): Promise<void> {
    const service = this.requireService();
    const edits = this.edits;
    const busy = () =>
      this.edits !== edits ||
      [...this.senders.values()].some((queue) => queue.busy) ||
      [...this.saves.values()].some((save) => save.pending);
    if (busy()) return;
    const known = { unsupported: this.unsupportedMenuIds, lightBar: this.lightBar };
    const { values, lightBar } = await service.readMenuValues(known);
    if (this.service !== service || busy()) return;
    const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
    if (!same(values, this.menuValues)) this.menuValues = values;
    if (lightBar && !same(lightBar, this.lightBar)) this.lightBar = lightBar;
  }

  /** What every LED shows at this moment; null when the firmware does not tell. */
  async readLeds(): Promise<Rgb[] | null> {
    return this.showsLeds ? this.requireService().readLeds() : null;
  }

  /** Milliseconds on the keyboard's clock, which drives its lighting effects. */
  readClock(): Promise<number> {
    return this.requireService().client.getUptime();
  }

  /** Waits for everything on its way to the keyboard. What is being typed is not. */
  async flushPendingWrites(): Promise<void> {
    const lighting = async () => {
      await this.allSent();
      await Promise.all([...this.saves.values()].map((save) => save.flush()));
    };
    await Promise.all([lighting(), this.macroMemory.idle()]);
  }

  private async allSent(): Promise<void> {
    await Promise.all([...this.senders.values()].map((queue) => queue.idle()));
  }

  // ---- layout options -------------------------------------------------------

  async setLayoutOptions(selected: number[]): Promise<void> {
    const definition = this.requireDefinition();
    const value = packLayoutOptions(selected, definition.layoutOptions);
    await this.requireService().client.setLayoutOptions(value);
    this.layoutOptions = unpackLayoutOptions(value, definition.layoutOptions);
  }

  // ---- tools ----------------------------------------------------------------

  readMatrix(): Promise<boolean[][]> {
    return this.requireService().readMatrix();
  }

  async identify(): Promise<void> {
    await this.requireService().identify();
  }

  /** Factory reset of everything VIA stores (only if the firmware allows it). */
  async resetEeprom(): Promise<void> {
    const service = this.requireService();
    await this.macroMemory.idle();
    await service.client.resetEeprom();
    this.macroMemory.drop();
    await this.loadOrLetGo(service.definition, this.definitionSource ?? 'builtin');
  }

  /**
   * Demo mode only: mirrors physical key presses on this computer onto the
   * simulated keyboard's switch matrix, using the base layer to find the key.
   */
  simulateKeyEvent(code: string, pressed: boolean): boolean {
    const device = this.device;
    if (!(device instanceof SimulatedKeyboard) || !this.codec) return false;
    const name = keycodeNameForCode(code);
    if (!name) return false;
    const keycode = this.codec.parse(name);
    let found = false;
    this.keymap[0]?.forEach((row, r) =>
      row.forEach((value, c) => {
        if (value !== keycode) return;
        device.setSwitch(r, c, pressed);
        found = true;
      }),
    );
    return found;
  }

  // ---- backup ---------------------------------------------------------------

  /**
   * What is on the keyboard now. Another program may have changed it, which the UI shows
   * only after connecting again: replacing it here could undo unsaved edits.
   */
  async readKeys(): Promise<Keys> {
    const service = this.requireService();
    const info = this.requireInfo();
    await this.macroMemory.idle();
    const keymap = await service.readKeymap(info.layerCount);
    const memory = await service.readMacroMemory(info);
    const macros = isCutOff(memory)
      ? null
      : decodeMacroBuffer(memory, info.macroCount, info.protocolVersion);
    if (this.service !== service) throw new Error('The keyboard was replaced meanwhile.');
    return { keymap, macros };
  }

  exportBackup({ keymap, macros } = this.keys): LayoutBackupFile {
    const definition = this.requireDefinition();
    return createBackup({
      definition,
      codec: this.requireCodec(),
      keymap,
      macros,
      layoutOptions:
        definition.layoutOptions.length > 0
          ? packLayoutOptions(this.layoutOptions, definition.layoutOptions)
          : null,
      customValues: $state.snapshot(this.menuValues),
    });
  }

  private get keys(): Keys {
    const macros = this.macroMemory.isSure ? this.macros : null;
    return { keymap: $state.snapshot(this.keymap), macros };
  }

  /** @throws {BackupError} when the backup does not fit this keyboard. */
  readBackup(json: unknown): { contents: BackupContents; warnings: string[] } {
    const info = this.requireInfo();
    const backup = parseBackup(json, {
      definition: this.requireDefinition(),
      codec: this.requireCodec(),
      layerCount: info.layerCount,
      macroCount: info.macroCount,
    });
    const { macros } = backup.contents;
    if (macros) this.macroMemory.check(macros);
    return backup;
  }

  /** Validates a backup and writes it to the keyboard. Returns warnings. */
  async importBackup(json: unknown): Promise<string[]> {
    const service = this.requireService();
    const info = this.requireInfo();
    const definition = this.requireDefinition();
    const { contents, warnings } = this.readBackup(json);

    this.steps.forget();
    await service.writeLayers(contents.layers, $state.snapshot(this.keymap));
    this.keymap = await service.readKeymap(info.layerCount);

    if (contents.macros) await this.macroMemory.replace(contents.macros, false);

    const controls = collectControls(definition.menus);
    const values = Object.entries(contents.customValues).flatMap(([id, bytes]) => {
      const control = controls.find((candidate) => candidate.id === id);
      if (!control || this.unsupportedMenuIds.includes(id)) return [];
      return [{ control, bytes: bytes.slice(0, control.width) }];
    });
    // QMK ignores brightness and colour while its lighting is off. So the effect is one that
    // is lit until the rest is set.
    const effects = values.filter(({ control }) => EFFECTS.includes(control.command.join(',')));
    for (const { control } of effects) this.setMenuValue(control, [SOLID]);
    await this.allSent();
    for (const { control, bytes } of values.filter((value) => !effects.includes(value)))
      this.setMenuValue(control, bytes);
    await this.allSent();
    for (const { control, bytes } of effects) this.setMenuValue(control, bytes);
    await this.flushPendingWrites();

    if (contents.layoutOptions !== null && definition.layoutOptions.length > 0) {
      await this.setLayoutOptions(
        unpackLayoutOptions(contents.layoutOptions, definition.layoutOptions),
      );
    }
    return warnings;
  }

  // ---- internals ------------------------------------------------------------

  private async load(definition: KeyboardDefinition, source: DefinitionSource): Promise<void> {
    const device = this.device;
    if (!device) throw new Error('No keyboard is open.');
    this.connection = { status: 'connecting', message: 'Reading the keyboard…' };
    this.channel?.dispose();
    this.channel = new CommandChannel(device);
    const client = await ViaClient.connect(this.channel);
    if (client.protocolVersion === 0 || client.protocolVersion === 0xffff) {
      throw new Error('The keyboard did not report a VIA protocol version.');
    }
    const service = new KeyboardService(client, definition);
    const info = await service.readInfo();
    const keymap = await service.readKeymap(info.layerCount);
    const codec = new KeycodeCodec({
      protocolVersion: info.protocolVersion,
      customKeycodes: definition.customKeycodes,
      layerCount: info.layerCount,
      macroCount: info.macroCount,
      lighting: definition.keycodeGroups.includes('qmk_lighting'),
      keyboardName: definition.name,
      legends: this.deps.legends,
    });
    const keyboard = vendorProductId(definition.vendorId, definition.productId);
    await this.macroMemory.open({ keyboard, service, info, codec, isDemo: this.isDemo });
    const menu = await service.readMenuValues();
    const leds = menu.lightBar && (await service.readLeds());

    this.service = service;
    this.showsLeds = leds !== null;
    this.senders.clear();
    this.dropSaves();
    this.definition = definition;
    this.definitionSource = source;
    this.info = info;
    this.codec = codec;
    this.keymap = keymap;
    this.steps.forget();
    this.menuValues = menu.values;
    this.lightBar = menu.lightBar;
    this.unsupportedMenuIds = menu.unsupported;
    this.layoutOptions = unpackLayoutOptions(info.layoutOptions ?? 0, definition.layoutOptions);
    this.connection = { status: 'ready' };
  }

  /** Reads the keyboard, or lets go of it and says why. */
  private async loadOrLetGo(
    definition: KeyboardDefinition,
    source: DefinitionSource,
  ): Promise<void> {
    try {
      await this.load(definition, source);
    } catch (error) {
      await this.teardown();
      this.resetState();
      this.connection = { status: 'error', message: connectErrorMessage(error) };
    }
  }

  private dropSaves(): void {
    for (const save of this.saves.values()) save.cancel();
    this.saves.clear();
  }

  private async teardown(): Promise<void> {
    this.macroMemory.close();
    this.dropSaves();
    this.senders.clear();
    this.channel?.dispose();
    this.channel = null;
    this.service = null;
    const device = this.device;
    this.device = null;
    if (device) await device.close().catch(() => undefined);
  }

  private resetState(): void {
    this.connection = { status: 'disconnected' };
    this.isDemo = false;
    this.productName = '';
    this.definition = null;
    this.definitionSource = null;
    this.info = null;
    this.codec = null;
    this.keymap = [];
    this.steps.forget();
    this.menuValues = {};
    this.lightBar = null;
    this.unsupportedMenuIds = [];
    this.layoutOptions = [];
  }

  private requireService(): KeyboardService {
    if (!this.service) throw new Error('No keyboard is connected.');
    return this.service;
  }

  private requireInfo(): DeviceInfo {
    if (!this.info) throw new Error('No keyboard is connected.');
    return this.info;
  }

  private requireDefinition(): KeyboardDefinition {
    if (!this.definition) throw new Error('No keyboard is connected.');
    return this.definition;
  }

  private requireCodec(): KeycodeCodec {
    if (!this.codec) throw new Error('No keyboard is connected.');
    return this.codec;
  }
}

function connectErrorMessage(error: unknown): string {
  const message = errorMessage(error);
  if (error instanceof DOMException && /open|access/i.test(message)) {
    return `${message} Close other apps that use the keyboard (such as VIA or the vendor's software) and try again.`;
  }
  return message;
}
