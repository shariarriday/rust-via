import { formatHex } from '$lib/utils/hex';

/** The keyboard did not answer a command in time. */
export class HidTimeoutError extends Error {
  readonly commandId: number;

  constructor(commandId: number, timeoutMs: number) {
    super(`The keyboard did not answer command ${formatHex(commandId, 2)} within ${timeoutMs} ms.`);
    this.name = 'HidTimeoutError';
    this.commandId = commandId;
  }
}

/** The firmware answered with `id_unhandled` (0xFF): the command is not supported. */
export class UnsupportedCommandError extends Error {
  readonly commandId: number;

  constructor(commandId: number, detail?: string) {
    super(
      `The keyboard firmware does not support command ${formatHex(commandId, 2)}` +
        (detail ? ` (${detail}).` : '.'),
    );
    this.name = 'UnsupportedCommandError';
    this.commandId = commandId;
  }
}

/** The command channel was disposed (device disconnected or closed). */
export class ChannelClosedError extends Error {
  constructor() {
    super('The connection to the keyboard was closed.');
    this.name = 'ChannelClosedError';
  }
}
