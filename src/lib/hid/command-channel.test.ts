import { afterEach, describe, expect, it, vi } from 'vitest';
import { CommandChannel, REPORT_SIZE } from './command-channel';
import { ChannelClosedError, HidTimeoutError, UnsupportedCommandError } from './errors';
import type { RawHidDevice } from './types';

/** A fake device whose responses are scripted by the test. */
class FakeDevice implements RawHidDevice {
  readonly productName = 'Fake';
  readonly vendorId = 1;
  readonly productId = 2;
  readonly opened = true;
  readonly sent: Uint8Array[] = [];
  respond: (request: Uint8Array) => Uint8Array | null = (request) => request.slice();
  failNextSend: Error | null = null;
  private listener: ((data: Uint8Array) => void) | null = null;

  async open() {}
  async close() {}
  matches() {
    return false;
  }

  onInputReport(listener: (data: Uint8Array) => void) {
    this.listener = listener;
    return () => {
      this.listener = null;
    };
  }

  emit(bytes: number[]) {
    const data = new Uint8Array(REPORT_SIZE);
    data.set(bytes);
    this.listener?.(data);
  }

  async sendReport(data: Uint8Array) {
    if (this.failNextSend) {
      const error = this.failNextSend;
      this.failNextSend = null;
      throw error;
    }
    this.sent.push(data);
    const response = this.respond(data);
    if (response) queueMicrotask(() => this.listener?.(response));
  }

  get hasListener() {
    return this.listener !== null;
  }
}

afterEach(() => {
  vi.useRealTimers();
});

describe('CommandChannel', () => {
  it('pads requests to the report size and resolves with the echoed response', async () => {
    const device = new FakeDevice();
    const channel = new CommandChannel(device);
    const response = await channel.send([0x01]);
    expect(device.sent[0]).toHaveLength(REPORT_SIZE);
    expect(response[0]).toBe(0x01);
  });

  it('runs commands one at a time in order', async () => {
    const device = new FakeDevice();
    let inFlight = 0;
    let maxInFlight = 0;
    device.respond = (request) => {
      inFlight++;
      maxInFlight = Math.max(maxInFlight, inFlight);
      setTimeout(() => {
        inFlight--;
        device.emit([...request]);
      }, 1);
      return null;
    };
    const channel = new CommandChannel(device);
    const results = await Promise.all([1, 2, 3].map((id) => channel.send([id])));
    expect(results.map((r) => r[0])).toEqual([1, 2, 3]);
    expect(maxInFlight).toBe(1);
  });

  it('ignores reports that do not echo the request', async () => {
    const device = new FakeDevice();
    device.respond = (request) => {
      queueMicrotask(() => {
        device.emit([0x04, 9, 9, 9]); // stale answer for another key
        device.emit([...request.slice(0, 4), 0x12, 0x34]);
      });
      return null;
    };
    const channel = new CommandChannel(device);
    const response = await channel.send([0x04, 0, 1, 2], { echo: 4 });
    expect(Array.from(response.slice(0, 6))).toEqual([0x04, 0, 1, 2, 0x12, 0x34]);
  });

  it('rejects with UnsupportedCommandError when the firmware answers 0xFF', async () => {
    const device = new FakeDevice();
    device.respond = (request) => {
      const response = request.slice();
      response[0] = 0xff;
      return response;
    };
    const channel = new CommandChannel(device);
    await expect(channel.send([0x0b])).rejects.toBeInstanceOf(UnsupportedCommandError);
  });

  it('times out when there is no answer and continues with the next command', async () => {
    vi.useFakeTimers();
    const device = new FakeDevice();
    device.respond = () => null;
    const channel = new CommandChannel(device, { timeoutMs: 50 });
    const first = channel.send([0x01]);
    const assertion = expect(first).rejects.toBeInstanceOf(HidTimeoutError);
    await vi.advanceTimersByTimeAsync(60);
    await assertion;

    device.respond = (request) => request.slice();
    vi.useRealTimers();
    await expect(channel.send([0x02])).resolves.toBeInstanceOf(Uint8Array);
  });

  it('propagates send failures', async () => {
    const device = new FakeDevice();
    device.failNextSend = new Error('device lost');
    const channel = new CommandChannel(device);
    await expect(channel.send([0x01])).rejects.toThrow('device lost');
  });

  it('validates command bytes', async () => {
    const channel = new CommandChannel(new FakeDevice());
    await expect(channel.send([])).rejects.toBeInstanceOf(RangeError);
    await expect(channel.send(new Array<number>(33).fill(0))).rejects.toBeInstanceOf(RangeError);
    await expect(channel.send([256])).rejects.toBeInstanceOf(RangeError);
  });

  it('fails pending and later commands after dispose', async () => {
    const device = new FakeDevice();
    device.respond = () => null;
    const channel = new CommandChannel(device);
    const pending = channel.send([0x01]);
    await Promise.resolve();
    channel.dispose();
    await expect(pending).rejects.toBeInstanceOf(ChannelClosedError);
    await expect(channel.send([0x01])).rejects.toBeInstanceOf(ChannelClosedError);
    expect(device.hasListener).toBe(false);
  });
});
