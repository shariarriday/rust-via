import { ChannelClosedError, HidTimeoutError, UnsupportedCommandError } from './errors';
import type { RawHidDevice } from './types';

/** VIA exchanges 32-byte raw HID reports. */
export const REPORT_SIZE = 32;
/** First byte of a response when the firmware does not know the command. */
export const UNHANDLED_RESPONSE = 0xff;

export interface CommandChannelOptions {
  /** How long to wait for an answer before failing (ms). */
  timeoutMs?: number;
  /** Size of a report in bytes. */
  reportSize?: number;
}

export interface SendOptions {
  /**
   * How many leading request bytes the response must echo back. VIA firmware
   * echoes the command id and its parameters, which lets us ignore stray
   * reports (e.g. a late answer to a request that already timed out).
   * Defaults to 1 (the command id).
   */
  echo?: number;
  timeoutMs?: number;
}

interface PendingRequest {
  readonly request: Uint8Array;
  readonly echo: number;
  resolve(response: Uint8Array): void;
  reject(error: Error): void;
}

/**
 * Request/response channel on top of a raw HID device.
 *
 * VIA is a strict ping-pong protocol, so commands are queued and executed one
 * at a time. Each response is matched to its request by echo bytes.
 */
export class CommandChannel {
  readonly reportSize: number;
  private readonly timeoutMs: number;
  private readonly unsubscribe: () => void;
  private tail: Promise<unknown> = Promise.resolve();
  private pending: PendingRequest | null = null;
  private disposed = false;

  constructor(
    private readonly device: RawHidDevice,
    options: CommandChannelOptions = {},
  ) {
    this.reportSize = options.reportSize ?? REPORT_SIZE;
    this.timeoutMs = options.timeoutMs ?? 1000;
    this.unsubscribe = device.onInputReport((data) => this.handleInputReport(data));
  }

  /** Queues a command and resolves with the full response report. */
  send(bytes: readonly number[], options: SendOptions = {}): Promise<Uint8Array> {
    const run = () => this.exchange(bytes, options);
    const result = this.tail.then(run, run);
    this.tail = result.catch(() => undefined);
    return result;
  }

  /** Stops listening and fails the in-flight and queued commands. */
  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.unsubscribe();
    this.pending?.reject(new ChannelClosedError());
  }

  private exchange(bytes: readonly number[], options: SendOptions): Promise<Uint8Array> {
    if (this.disposed) return Promise.reject(new ChannelClosedError());
    if (bytes.length === 0 || bytes.length > this.reportSize) {
      return Promise.reject(
        new RangeError(`A command must be 1-${this.reportSize} bytes, got ${bytes.length}.`),
      );
    }
    if (bytes.some((byte) => !Number.isInteger(byte) || byte < 0 || byte > 0xff)) {
      return Promise.reject(new RangeError('Command bytes must be integers between 0 and 255.'));
    }

    const request = new Uint8Array(this.reportSize);
    request.set(bytes);
    const echo = Math.min(Math.max(options.echo ?? 1, 1), bytes.length);
    const timeoutMs = options.timeoutMs ?? this.timeoutMs;

    return new Promise<Uint8Array>((resolve, reject) => {
      const settle = (action: () => void) => {
        clearTimeout(timer);
        if (this.pending === entry) this.pending = null;
        action();
      };
      const entry: PendingRequest = {
        request,
        echo,
        resolve: (response) => settle(() => resolve(response)),
        reject: (error) => settle(() => reject(error)),
      };
      const timer = setTimeout(
        () => entry.reject(new HidTimeoutError(request[0] ?? 0, timeoutMs)),
        timeoutMs,
      );
      this.pending = entry;
      this.device.sendReport(request).catch((error: unknown) => {
        if (this.pending === entry) entry.reject(toError(error));
      });
    });
  }

  private handleInputReport(data: Uint8Array): void {
    const entry = this.pending;
    if (!entry) return;
    const { request, echo } = entry;
    const commandId = request[0];
    const unhandled = data[0] === UNHANDLED_RESPONSE && commandId !== UNHANDLED_RESPONSE;
    if (!unhandled && data[0] !== commandId) return;
    for (let i = 1; i < echo; i++) {
      if (data[i] !== request[i]) return;
    }
    if (unhandled) {
      entry.reject(new UnsupportedCommandError(commandId ?? 0));
    } else {
      entry.resolve(data.slice());
    }
  }
}

function toError(error: unknown): Error {
  return error instanceof Error ? error : new Error(String(error));
}
