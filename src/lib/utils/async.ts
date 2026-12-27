export const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/**
 * Runs an async task for the most recent value only. While a run is in
 * progress, newer values replace older pending ones, so dragging a slider
 * sends at most one in-flight command plus the final value.
 */
export class LatestValueQueue<T> {
  private pending: { value: T } | null = null;
  private running: Promise<void> | null = null;

  constructor(
    private readonly task: (value: T) => Promise<void>,
    private readonly onError: (error: unknown) => void,
  ) {}

  push(value: T): Promise<void> {
    this.pending = { value };
    this.running ??= this.drain();
    return this.running;
  }

  get busy(): boolean {
    return this.running !== null;
  }

  /** Resolves once every pushed value has been processed. */
  idle(): Promise<void> {
    return this.running ?? Promise.resolve();
  }

  private async drain(): Promise<void> {
    try {
      while (this.pending) {
        const { value } = this.pending;
        this.pending = null;
        try {
          await this.task(value);
        } catch (error) {
          this.onError(error);
        }
      }
    } finally {
      this.running = null;
    }
  }
}

export interface Debounced {
  (): void;
  /** Runs a pending call immediately. */
  flush(): Promise<void>;
  /** Whether a call is waiting to run. */
  readonly pending: boolean;
  cancel(): void;
}

/** Debounces an async function; `flush` runs a pending call right away. */
export function debounce(fn: () => Promise<void> | void, waitMs: number): Debounced {
  let timer: ReturnType<typeof setTimeout> | null = null;
  const run = async () => {
    timer = null;
    await fn();
  };
  const debounced = (() => {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => void run(), waitMs);
  }) as Debounced;
  debounced.flush = async () => {
    if (!timer) return;
    clearTimeout(timer);
    await run();
  };
  debounced.cancel = () => {
    if (timer) clearTimeout(timer);
    timer = null;
  };
  Object.defineProperty(debounced, 'pending', { get: () => timer !== null });
  return debounced;
}

/** A readable message for any thrown value. */
export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  if (typeof error === 'object' && error !== null && 'message' in error) {
    const { message } = error;
    if (typeof message === 'string' && message) return message;
  }
  return typeof error === 'string' ? error : 'Something went wrong.';
}
