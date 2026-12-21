export interface ConfirmRequest {
  readonly title: string;
  readonly message: string;
  readonly confirmLabel?: string;
  readonly danger?: boolean;
}

interface PendingConfirm extends ConfirmRequest {
  readonly resolve: (confirmed: boolean) => void;
}

/** Promise-based confirmation dialog: `if (await confirm.ask({...})) ...`. */
export class ConfirmStore {
  current = $state<PendingConfirm | null>(null);

  ask = (request: ConfirmRequest): Promise<boolean> => {
    this.current?.resolve(false);
    return new Promise((resolve) => {
      this.current = { ...request, resolve };
    });
  };

  answer = (confirmed: boolean) => {
    const pending = this.current;
    this.current = null;
    pending?.resolve(confirmed);
  };
}
