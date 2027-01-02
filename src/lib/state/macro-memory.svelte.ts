import { SvelteMap } from 'svelte/reactivity';
import { UnsupportedCommandError } from '$lib/hid/errors';
import type { KeycodeCodec } from '$lib/keycodes/codec';
import { decodeMacro, encodeMacro } from '$lib/macros/buffer';
import { finished, type Job, type Journal } from '$lib/macros/journal';
import {
  isBlank,
  isCutOff,
  joinMacros,
  packMacros,
  sameBytes,
  splitMacros,
  type Bytes,
} from '$lib/macros/memory';
import { formatMacroText, parseMacroText } from '$lib/macros/text';
import { MacroError, type MacroAction } from '$lib/macros/types';
import type { DeviceInfo, KeyboardService } from '$lib/services/keyboard-service';
import { errorMessage, LatestValueQueue, sleep } from '$lib/utils/async';
import type { ToastKind } from './toasts.svelte';

/** A connected keyboard. */
interface Place {
  /** Its vendor and product id. */
  readonly keyboard: number;
  readonly service: KeyboardService;
  readonly info: DeviceInfo;
  readonly codec: KeycodeCodec;
  readonly isDemo: boolean;
}

interface Typed {
  readonly index: number;
  readonly text: string;
}

/** What was typed for a macro and is not on the keyboard. */
interface Draft {
  readonly text: string;
  readonly reason: string;
  /** It may have been typed for another keyboard, so it waits for the user's word. */
  readonly rests?: boolean;
}

/** How a macro is to be: on the keyboard, and as it was typed if it cannot be there. */
export interface MacroChange {
  readonly index: number;
  readonly bytes: Bytes;
  readonly draft: Draft | null;
}

/** What was typed for a keyboard that went away. */
interface Kept {
  readonly keyboard: number;
  /** What was on it, and on its way there, which is all that tells it from others. */
  readonly memories: readonly Bytes[];
  readonly job: Job | null;
  readonly drafts: readonly (readonly [index: number, Draft])[];
}

/** What is being written. */
interface Flight {
  readonly after: Bytes;
  /** Left out for the demo. */
  readonly job: Job | null;
}

/** Before a write is tried again, as the core may have to open the keyboard first. */
const PAUSE_MS = 250;
const NONE: Bytes = [];

const without = (texts: readonly Typed[], { index }: Pick<Typed, 'index'>) =>
  texts.filter((one) => one.index !== index);

/**
 * The macros in the memory of the keyboard. Edits save themselves once their entry is left:
 * `occasions` says when. That memory wears, so nothing is written while somebody types or when
 * nothing differs, and then only what does.
 */
export class MacroMemory {
  private place = $state.raw<Place | null>(null);
  /** As the keyboard is to have it: without what cannot be saved. */
  private wanted = $state.raw<Bytes>(NONE);
  /** As the keyboard has it, as far as the app has seen. */
  private saved = $state.raw<Bytes>(NONE);
  /** What is being typed. It is not meant yet. */
  private typed = $state.raw<Typed | null>(null);
  private readonly drafts = new SvelteMap<number, Draft>();
  /** Texts on their way to the keyboard, which may be unplugged before they are there. */
  private sending: readonly Typed[] = [];
  /** What was begun and has not come to its end, or has failed. */
  private flight: Flight | null = null;
  /** All there is gets replaced, whatever another program has put there. */
  private isWhole = false;
  private kept = $state.raw<readonly Kept[]>([]);
  /** Writing them was cut off, and the app does not know what is missing. */
  cutOff = $state(false);
  /** What the app may have been writing then, to this keyboard or to another one like it. */
  private offer = $state.raw<Bytes | null>(null);
  /** Why the last edits are not saved, if that failed. */
  problem = $state('');
  private readonly queue = new LatestValueQueue<Place>(
    (place) => this.send(place),
    () => undefined,
  );

  /** How many macros there can be. */
  readonly count: number = $derived(this.saved.length ? (this.place?.info.macroCount ?? 0) : 0);
  /** What each does, once everything is saved. */
  readonly all: MacroAction[][] = $derived.by(() => {
    const version = this.place?.info.protocolVersion ?? 0;
    return this.split(this.wanted).map((bytes) => decodeMacro(bytes, version));
  });
  /** Something was typed that is saved once the user is done with it. */
  readonly waits: boolean = $derived(
    this.typed !== null && this.typed.text !== this.settled(this.typed.index),
  );
  readonly dirty: boolean = $derived(this.wanted !== this.saved);
  /** Whether the keyboard plays `all`, or is about to. */
  readonly isSure: boolean = $derived(!this.cutOff && !this.problem);
  /** How much of the memory is in use, with what is being typed if there is room for it. */
  readonly used: number = $derived.by(() => {
    let macros = this.split(this.wanted);
    try {
      if (this.typed) macros = this.fit(macros, this.typed);
    } catch {
      // Its line says so.
    }
    return packMacros(macros).length;
  });

  constructor(
    private readonly journal: Journal,
    /** Is told how macros were before an edit, which is a step to go back to. */
    private readonly note: (before: readonly MacroChange[]) => void,
    private readonly tell: (kind: ToastKind, message: string) => unknown,
  ) {}

  /** How many bytes the keyboard has for macros. */
  get size(): number {
    return this.saved.length;
  }

  // ---- the keyboard ---------------------------------------------------------

  /** Takes the macros of a keyboard that was just connected, and finishes what was cut off. */
  async open(place: Place): Promise<void> {
    const found = await place.service.readMacroMemory(place.info);
    const job = place.isDemo ? null : this.journal.find(place.keyboard, found);
    const after = job && finished(job, found);
    // VIA begins like that on any keyboard, so then it takes the user to tell.
    const isSure = after !== null && !isBlank(found);
    this.place = place;
    this.saved = found;
    this.wanted = isSure ? after : found;
    this.cutOff = !isSure && isCutOff(found);
    this.offer = isSure ? null : after;
    this.problem = '';
    this.drop();
    if (!place.isDemo) this.takeUp(place.keyboard, found, job, isSure);
    await this.write();
    if (this.place !== place) return;
    if (this.cutOff)
      this.tell(
        'error',
        'Writing the macros of this keyboard was cut off, so it plays none. See Keyboard macros in the Keymap tab.',
      );
    else if (isSure && !this.dirty)
      this.tell('info', 'Your macros are on the keyboard now. Saving them was cut off before.');
  }

  /** Brings back what was typed for this keyboard before it went away. */
  private takeUp(keyboard: number, found: Bytes, job: Job | null, isSure: boolean): void {
    const missing = ({ drafts }: Kept) =>
      drafts.filter(([index, { text }]) => !this.isThere({ index, text }));
    if (isSure) {
      // What was on its way is there by now, and was never meant for another one like it.
      this.kept = this.kept
        .map((one) => (one.keyboard === keyboard ? { ...one, drafts: missing(one) } : one))
        .filter(({ drafts }) => drafts.length);
    }
    const isIts = ({ memories, job: last }: Kept) =>
      job ? last === job : memories.some((memory) => sameBytes(memory, found));
    const kept = this.kept.find((one) => one.keyboard === keyboard && isIts(one));
    if (!kept) return;
    this.kept = this.kept.filter((one) => one !== kept);
    for (const [index, draft] of missing(kept)) this.drafts.set(index, { ...draft, rests: true });
  }

  /** The keyboard is gone. Returns what became of the last edits; empty when they are saved. */
  close(): string {
    const { place, typed, dirty } = this;
    if (!place) return '';
    const unsaved = typed && this.waits ? [...without(this.sending, typed), typed] : this.sending;
    const reason = 'the keyboard was unplugged first.';
    const drafts = [
      ...[...this.drafts].filter(([index]) => !unsaved.some((one) => one.index === index)),
      ...unsaved.map(({ index, text }) => [index, { text, reason }] as const),
    ];
    if (drafts.length && !place.isDemo) {
      const { saved, flight } = this;
      const memories = flight ? [saved, flight.after] : [saved];
      const job = flight?.job ?? null;
      this.kept = [...this.kept, { keyboard: place.keyboard, memories, job, drafts }];
    }
    this.place = null;
    this.flight = null;
    this.isWhole = false;
    this.saved = this.wanted = NONE;
    this.cutOff = false;
    this.offer = null;
    this.problem = '';
    this.drop();
    if (place.isDemo) return '';
    if (unsaved.length)
      return 'What you typed for its macros is not saved yet. It is here again once the keyboard is.';
    return dirty
      ? 'Your last change to its macros is not saved: it was disconnected too soon.'
      : '';
  }

  /** Forgets what was typed and is not saved, as everything gets replaced. */
  drop(): void {
    this.typed = null;
    this.drafts.clear();
    this.sending = [];
  }

  /** What is there although it was cut off is what the user wants. */
  useAsTheyAre(): Promise<void> {
    if (this.cutOff && !this.dirty) this.wanted = joinMacros(this.split(this.wanted), this.size);
    return this.write();
  }

  /** Whether the app may know what is missing of what was cut off. */
  get canFinish(): boolean {
    return this.cutOff && this.offer !== null && !isBlank(this.offer);
  }

  /** What the app was writing when it was cut off was meant for this keyboard. */
  finish(): Promise<void> {
    if (this.offer) this.wanted = this.offer;
    for (const [index, { text }] of [...this.drafts])
      if (this.isThere({ index, text })) this.drafts.delete(index);
    return this.write();
  }

  /** Waits for what is on its way. What is being typed is not. */
  idle(): Promise<void> {
    return this.queue.idle();
  }

  // ---- what there is --------------------------------------------------------

  /** Whether there is anything in a macro, or was typed for it. */
  has(index: number): boolean {
    const isThere = (this.split(this.wanted)[index]?.length ?? 0) > 0;
    return isThere || this.drafts.has(index) || this.typed?.index === index;
  }

  textOf(index: number): string {
    return this.typed?.index === index ? this.typed.text : this.settled(index);
  }

  /** What a macro does, also while it is typed. */
  actionsOf(index: number): readonly MacroAction[] {
    try {
      if (this.typed?.index === index) return this.parse(this.typed.text);
    } catch {
      // `matterOf` tells why.
    }
    return this.all[index] ?? [];
  }

  /** Why a macro cannot be saved as it is now, or is not; null for one that is fine. */
  matterOf(index: number): string | null {
    if (this.typed?.index !== index) return this.drafts.get(index)?.reason ?? null;
    try {
      this.fit(this.split(this.wanted), this.typed);
      return null;
    } catch (error) {
      return errorMessage(error);
    }
  }

  /** Whether there are bytes in a macro that its text does not tell, as the app cannot read them. */
  hasMore(index: number): boolean {
    const bytes = this.split(this.wanted)[index] ?? [];
    try {
      const version = this.place?.info.protocolVersion ?? 0;
      return !sameBytes(encodeMacro(this.all[index] ?? [], version), bytes);
    } catch {
      return true;
    }
  }

  /** Whether a text was typed before the keyboard went away, and waits for the user's word. */
  rests(index: number): boolean {
    return this.typed?.index !== index && this.drafts.get(index)?.rests === true;
  }

  /** The macros that are not saved as they were typed. */
  get amiss(): number[] {
    return [...this.drafts.keys()].sort((a, b) => a - b);
  }

  /** Whether quitting has something to do first. The demo's macros are nobody's. */
  get unsaved(): boolean {
    return (!this.place?.isDemo && (this.waits || this.dirty)) || this.loss !== '';
  }

  /** What quitting would lose, as it cannot be saved; empty for nothing. */
  get loss(): string {
    const isReal = !this.place?.isDemo;
    const problem = isReal && this.problem;
    const all = [...(isReal ? this.drafts : []), ...this.kept.flatMap(({ drafts }) => drafts)];
    const names = all.map(([index]) => `M${index}`).join(', ');
    return [
      problem && `Your last changes to the keyboard's macros could not be saved: ${problem}`,
      all.length === 1 && `The keyboard macro ${names} is not saved: ${all[0]![1].reason}`,
      all.length > 1 && `These keyboard macros are not saved: ${names}.`,
    ]
      .filter(Boolean)
      .join(' ');
  }

  // ---- editing --------------------------------------------------------------

  /** The user is typing. Nothing is saved until they are `done`. */
  type(index: number, text: string): void {
    if (this.typed && this.typed.index !== index) void this.done();
    this.typed = { index, text };
  }

  /**
   * What was typed is meant: saves it, and what could not be saved before. Never fails: what
   * cannot be saved stays with its reason, and `problem` tells when the keyboard did not take
   * the rest.
   */
  done(): Promise<void> {
    this.take();
    return this.write();
  }

  /** Saves what was typed before the keyboard went away. */
  saveAfterAll(index: number): Promise<void> {
    const draft = this.drafts.get(index);
    if (draft) this.drafts.set(index, { ...draft, rests: false });
    return this.done();
  }

  /** Empties macros, which is a step of its own. */
  remove(indexes: readonly number[]): void {
    void this.done();
    this.step(this.put(indexes.map((index) => ({ index, bytes: [], draft: null }))));
  }

  /** Makes macros as they are to be. Returns how those were that it changes. */
  put(changes: readonly MacroChange[]): MacroChange[] {
    if (!changes.length) return [];
    const macros = this.split(this.wanted);
    const was = changes.map(({ index }) => this.stateOf(index, macros));
    for (const { index, bytes } of changes) macros[index] = bytes;
    // When there is no room for them, nothing has changed.
    const wanted = joinMacros(macros, this.size);
    for (const { index, draft } of changes) {
      if (draft) this.drafts.set(index, draft);
      else this.drafts.delete(index);
      this.sending = without(this.sending, { index });
    }
    if (was.some(({ index, bytes }) => !sameBytes(bytes, macros[index]!))) this.wanted = wanted;
    void this.write();
    return this.changed(was, macros);
  }

  /**
   * Puts these in the place of all there are. That is a step to undo, or has the user start
   * afresh.
   * @throws when they do not fit, or the keyboard did not take them.
   */
  async replace(macros: readonly (readonly MacroAction[])[], isStep: boolean): Promise<void> {
    const { place } = this;
    if (!place) throw new Error('No keyboard is connected.');
    if (!this.count) return;
    const before = this.put(
      this.encode(macros).map((bytes, index) => ({ index, bytes, draft: null })),
    );
    this.drop();
    if (isStep) this.step(before);
    // Also when nothing differs from what was there when it was read.
    this.isWhole = true;
    this.wanted = joinMacros(this.split(this.wanted), this.size);
    await this.write();
    if (this.place !== place || this.dirty)
      throw new Error(this.problem || 'The keyboard was unplugged or replaced.');
  }

  /** @throws {MacroError} when the keyboard cannot have these. */
  check(macros: readonly (readonly MacroAction[])[]): void {
    joinMacros(this.encode(macros), this.size);
  }

  // ---- internals ------------------------------------------------------------

  private split(memory: Bytes): Bytes[] {
    return splitMacros(memory, this.count);
  }

  /** A macro as text while nobody types it: as it could not be saved, or as it is. */
  private settled(index: number): string {
    const nameOf = (code: number) => this.place?.codec.format(code) ?? '';
    return this.drafts.get(index)?.text ?? formatMacroText(this.all[index] ?? [], nameOf);
  }

  /** As bytes. Those that do what is there already stay as they are there. */
  private encode(macros: readonly (readonly MacroAction[])[]): Bytes[] {
    const version = this.place?.info.protocolVersion ?? 0;
    return this.split(this.wanted).map((bytes, index) => {
      const macro = macros[index] ?? [];
      const isThere = JSON.stringify(macro) === JSON.stringify(this.all[index]);
      return isThere ? bytes : encodeMacro(macro, version);
    });
  }

  private parse(text: string): MacroAction[] {
    return parseMacroText(text, (name) => this.place!.codec.parse(name));
  }

  /** The macros with one as it was typed. @throws when it is wrong, or there is no room. */
  private fit(macros: readonly Bytes[], { index, text }: Typed): Bytes[] {
    const version = this.place?.info.protocolVersion ?? 0;
    const next = macros.with(index, encodeMacro(this.parse(text), version));
    joinMacros(next, this.size);
    return next;
  }

  /** Whether a macro does already what a text says. */
  private isThere(typed: Typed): boolean {
    const macros = this.split(this.wanted);
    try {
      return sameBytes(this.fit(macros, typed)[typed.index]!, macros[typed.index]!);
    } catch {
      return false;
    }
  }

  private step(before: readonly MacroChange[]): void {
    if (before.length) this.note(before);
  }

  private stateOf(index: number, macros: readonly Bytes[]): MacroChange {
    return { index, bytes: macros[index] ?? [], draft: this.drafts.get(index) ?? null };
  }

  /** Those that are not as they were. */
  private changed(was: readonly MacroChange[], macros: readonly Bytes[]): MacroChange[] {
    return was.filter(({ index, bytes, draft }) => {
      const now = this.stateOf(index, macros);
      return !sameBytes(bytes, now.bytes) || draft?.text !== now.draft?.text;
    });
  }

  /** Takes what was typed as meant, as far as it can be. What that changes is one step. */
  private take(): void {
    if (!this.place) return;
    const typed = this.waits ? this.typed : null;
    this.typed = null;
    const waiting = [...this.drafts]
      .filter(([index, { rests }]) => !rests && index !== typed?.index)
      .map(([index, { text }]) => ({ index, text }));
    // First what was typed, as it may make room for the others.
    const texts = [...(typed ? [typed] : []), ...waiting];
    let macros = this.split(this.wanted);
    const was = texts.map(({ index }) => this.stateOf(index, macros));
    for (const one of texts) {
      try {
        macros = this.fit(macros, one);
        this.drafts.delete(one.index);
        this.sending = [...without(this.sending, one), one];
      } catch (error) {
        this.drafts.set(one.index, { text: one.text, reason: errorMessage(error) });
      }
    }
    const before = this.changed(was, macros);
    if (before.some(({ index, bytes }) => !sameBytes(bytes, macros[index]!)))
      this.wanted = joinMacros(macros, this.size);
    // Somebody may have written the same in another way.
    if (!this.dirty) this.sending = [];
    this.step(before);
  }

  /** Has the keyboard catch up, if it is behind. */
  private write(): Promise<void> {
    return this.place && this.dirty ? this.queue.push(this.place) : this.queue.idle();
  }

  private async send(place: Place): Promise<void> {
    for (let tries = 2; this.place === place && this.dirty; tries--) {
      try {
        await this.transfer(place);
      } catch (error) {
        if (this.place !== place) return;
        const isFinal = error instanceof MacroError || error instanceof UnsupportedCommandError;
        if (isFinal || tries <= 1) return this.fail(errorMessage(error));
        await sleep(PAUSE_MS);
      }
    }
  }

  private async transfer(place: Place): Promise<void> {
    const { service, info, keyboard, isDemo } = place;
    const now = await service.readMacroMemory(info);
    if (this.place !== place) return;
    // Only now, as there may have been edits while it was read. Later ones build on this.
    const after = this.isWhole || isCutOff(now) ? this.wanted : this.merge(now);
    this.wanted = after;
    this.isWhole = false;
    if (!isCutOff(now)) this.saved = now;
    if (this.flight?.job) this.journal.drop(this.flight.job);
    if (!sameBytes(now, after)) {
      const job = isDemo ? null : this.journal.begin(keyboard, now, after);
      this.flight = { after, job };
      await service.client.writeMacroBuffer(now, after);
      if (job) this.journal.end(keyboard, after);
      if (this.place !== place) return;
    }
    this.flight = null;
    this.saved = after;
    this.cutOff = false;
    this.offer = null;
    this.problem = '';
    if (!this.dirty) this.sending = [];
  }

  /** Leaves the macros alone that only another program has changed since they were read. */
  private merge(now: Bytes): Bytes {
    if (sameBytes(now, this.saved)) return this.wanted;
    const [theirs, before] = [this.split(now), this.split(this.saved)];
    const macros = this.split(this.wanted).map((ours, index) =>
      sameBytes(ours, before[index]!) ? theirs[index]! : ours,
    );
    return joinMacros(macros, this.size);
  }

  private fail(reason: string): void {
    if (reason !== this.problem)
      this.tell('error', `Could not save the keyboard's macros: ${reason}`);
    this.problem = reason;
  }
}
