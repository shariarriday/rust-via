export type ToastKind = 'info' | 'success' | 'error';

export interface Toast {
  readonly id: number;
  readonly kind: ToastKind;
  readonly message: string;
}

/** Short-lived notifications shown in the corner of the screen. */
export class ToastStore {
  items = $state<Toast[]>([]);
  private nextId = 1;

  push = (kind: ToastKind, message: string, timeoutMs = kind === 'error' ? 7000 : 3500) => {
    const id = this.nextId++;
    this.items = [...this.items.slice(-4), { id, kind, message }];
    if (timeoutMs > 0) setTimeout(() => this.dismiss(id), timeoutMs);
    return id;
  };

  dismiss = (id: number) => {
    this.items = this.items.filter((toast) => toast.id !== id);
  };
}
