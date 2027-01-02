import { hashOf } from '$lib/utils/hash';
import { isCutOff, type Bytes } from './memory';

/** Bytes that are to be others. */
interface Change {
  readonly at: number;
  readonly before: Bytes;
  readonly after: Bytes;
}

/** Macros on their way to a keyboard, which may be unplugged at any moment. */
export interface Job {
  /** Its vendor and product id. */
  readonly keyboard: number;
  /** When it was begun. */
  readonly since: number;
  /** How much memory the keyboard has for macros. */
  readonly size: number;
  readonly changes: readonly Change[];
  /** Tells whether everything else is still the same, without having it here. */
  readonly rest: string;
}

const PLACE = 'rust-via.macros';
/** Keyboards that were cut off and have not come back. */
const MOST = 4;
/** Long enough to come back to a keyboard. After that there is less to lose than to mix up. */
const LASTS_MS = 3 * 24 * 60 * 60 * 1000;

const isChange = (one: unknown): boolean =>
  typeof one === 'object' &&
  one !== null &&
  'at' in one &&
  typeof one.at === 'number' &&
  'before' in one &&
  Array.isArray(one.before) &&
  'after' in one &&
  Array.isArray(one.after);

const isJob = (one: unknown): one is Job =>
  typeof one === 'object' &&
  one !== null &&
  'since' in one &&
  typeof one.since === 'number' &&
  'changes' in one &&
  Array.isArray(one.changes) &&
  one.changes.every(isChange);

/** Everything but the last byte, which only says whether somebody is writing. */
const bodyOf = (memory: Bytes) => memory.slice(0, -1);

function changesOf(before: Bytes, after: Bytes): Change[] {
  const changes: { at: number; before: number[]; after: number[] }[] = [];
  bodyOf(after).forEach((byte, i) => {
    const was = before[i] ?? 0;
    if (byte === was) return;
    const last = changes.at(-1);
    if (last && last.at + last.after.length === i) {
      last.before.push(was);
      last.after.push(byte);
    } else changes.push({ at: i, before: [was], after: [byte] });
  });
  return changes;
}

/** A memory with something else where a job changes it. */
function withChanges(memory: Bytes, { changes }: Pick<Job, 'changes'>, as: (one: Change) => Bytes) {
  const bytes = bodyOf(memory);
  for (const change of changes) bytes.splice(change.at, change.after.length, ...as(change));
  return bytes;
}

const restOf = (memory: Bytes, job: Pick<Job, 'changes'>) =>
  hashOf(withChanges(memory, job, ({ after }) => after.map(() => 0)).join());

/** Whether a memory is as a job has it, where it changes something and elsewhere. */
const fits = (
  job: Job,
  memory: Bytes,
  has: (byte: number | undefined, i: number, one: Change) => boolean,
) =>
  memory.length === job.size &&
  job.changes.every((one) => one.after.every((_, i) => has(memory[one.at + i], i, one))) &&
  restOf(memory, job) === job.rest;

/** Whether a memory was left half way: no byte of it is from anywhere else. */
const isHalfOf = (job: Job, memory: Bytes) =>
  isCutOff(memory) &&
  fits(job, memory, (byte, i, { before, after }) => byte === before[i] || byte === after[i]);

const isDone = (job: Job, memory: Bytes) =>
  !isCutOff(memory) && fits(job, memory, (byte, i, { after }) => byte === after[i]);

/** The memory once a job is finished that was left half way. */
export const finished = (job: Job, memory: Bytes): Bytes => [
  ...withChanges(memory, job, ({ after }) => after),
  0,
];

/**
 * Remembers what is being written to the macro memory of a keyboard, also when the app is ended
 * meanwhile. Whether a keyboard is the one it was written to is told by what is on it, as many
 * have no serial number. Macros may hold passwords, so only what changes is kept, and only until
 * it is written or a few days have passed.
 */
export class Journal {
  private jobs: readonly Job[] = [];

  constructor(private readonly storage: Pick<Storage, 'getItem' | 'setItem'> | null) {
    const { all, good } = this.read();
    this.jobs = good;
    this.keep(this.recent, all);
  }

  /** Something is about to be written. */
  begin(keyboard: number, before: Bytes, after: Bytes): Job {
    const changes = changesOf(before, after);
    const rest = restOf(before, { changes });
    const job = { keyboard, since: Date.now(), size: after.length, changes, rest };
    const others = this.recent.filter(
      (other) => other.keyboard !== keyboard || !(isHalfOf(other, before) || isDone(other, after)),
    );
    this.keep([...others, job].slice(-MOST));
    return job;
  }

  /** A keyboard has all of this, so whatever leads there has come to its end. */
  end(keyboard: number, memory: Bytes): void {
    this.keep(this.recent.filter((job) => job.keyboard !== keyboard || !isDone(job, memory)));
  }

  /** It failed, and something else takes its place. */
  drop(job: Job): void {
    this.keep(this.recent.filter((other) => other !== job));
  }

  /** What was being written to a keyboard when it was cut off; null when nobody knows. */
  find(keyboard: number, memory: Bytes): Job | null {
    this.end(keyboard, memory);
    return this.jobs.find((job) => job.keyboard === keyboard && isHalfOf(job, memory)) ?? null;
  }

  /** Those that are not too old, nor from a time to come, as when the clock was wrong. */
  private get recent(): readonly Job[] {
    return this.jobs.filter(({ since }) => Math.abs(Date.now() - since) < LASTS_MS);
  }

  private read(): { all: number; good: Job[] } {
    try {
      const jobs: unknown = JSON.parse(this.storage?.getItem(PLACE) ?? '[]');
      if (Array.isArray(jobs)) return { all: jobs.length, good: jobs.filter(isJob) };
    } catch {
      // Nobody can read it, so it goes.
    }
    return { all: 1, good: [] };
  }

  /** `stored` is how many there are in the storage by now. */
  private keep(jobs: readonly Job[], stored = this.jobs.length): void {
    const isSame = jobs.length === stored && jobs.every((job, i) => job === this.jobs[i]);
    this.jobs = jobs;
    if (isSame) return;
    try {
      this.storage?.setItem(PLACE, JSON.stringify(jobs));
    } catch {
      // Without room for it, it is known for as long as the app runs.
    }
  }
}
