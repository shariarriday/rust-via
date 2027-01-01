export type ToastKind = 'info' | 'success' | 'error';

/** Something to do about a message. */
export interface ToastAction {
  readonly label: string;
  readonly run: () => void;
}

export interface Toast {
  readonly id: number;
  readonly kind: ToastKind;
  readonly message: string;
  readonly timeoutMs: number;
  readonly action?: ToastAction | undefined;
}

/** Long enough to get to its button. */
const WITH_ACTION_MS = 10_000;

/** Short-lived notifications shown in the corner of the screen. */
export class ToastStore {
  items = $state.raw<readonly Toast[]>([]);
  private nextId = 1;
  private readonly timers: Record<number, ReturnType<typeof setTimeout>> = {};
  private readonly holds: Record<number, number> = {};

  push = (
    kind: ToastKind,
    message: string,
    timeoutMs = kind === 'error' ? 7000 : 3500,
    action?: ToastAction,
  ): number => {
    const id = this.nextId++;
    this.items = [...this.items.slice(-4), { id, kind, message, timeoutMs, action }];
    this.start(id);
    return id;
  };

  /** The same with a button. */
  offer = (kind: ToastKind, message: string, action: ToastAction): number =>
    this.push(kind, message, WITH_ACTION_MS, action);

  /** Has a message stay while the mouse or the focus is on it, which count by themselves. */
  hold = (id: number): void => {
    this.holds[id] = (this.holds[id] ?? 0) + 1;
    this.stop(id);
  };

  letGo = (id: number): void => {
    this.holds[id] = Math.max((this.holds[id] ?? 0) - 1, 0);
    if (!this.holds[id]) this.start(id);
  };

  dismiss = (id: number): void => {
    this.stop(id);
    delete this.holds[id];
    this.items = this.items.filter((toast) => toast.id !== id);
  };

  private start(id: number): void {
    this.stop(id);
    const timeoutMs = this.items.find((toast) => toast.id === id)?.timeoutMs ?? 0;
    if (timeoutMs > 0) this.timers[id] = setTimeout(() => this.dismiss(id), timeoutMs);
  }

  private stop(id: number): void {
    clearTimeout(this.timers[id]);
    delete this.timers[id];
  }
}
