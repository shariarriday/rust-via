import { afterEach, describe, expect, it, vi } from 'vitest';
import { FakeHid, FakeHidDevice } from '../../test/fake-hid';
import { nut65Keyboard } from '../../test/fixtures';
import { CommandChannel } from './command-channel';
import {
  getAuthorizedViaDevices,
  getWebHid,
  hasViaInterface,
  requestViaDevice,
  VIA_DEVICE_FILTER,
  WebHidDevice,
} from './webhid';

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('WebHID adapter', () => {
  it('detects WebHID support', () => {
    vi.stubGlobal('navigator', {});
    expect(getWebHid()).toBeNull();
    const hid = new FakeHid().asHid();
    vi.stubGlobal('navigator', { hid });
    expect(getWebHid()).toBe(hid);
  });

  it('recognises the VIA raw HID interface', () => {
    const keyboard = nut65Keyboard();
    expect(hasViaInterface(new FakeHidDevice(keyboard).asHidDevice())).toBe(true);
    expect(hasViaInterface(new FakeHidDevice(keyboard, { via: false }).asHidDevice())).toBe(false);
  });

  it('opens, exchanges reports without a report id and closes', async () => {
    const fake = new FakeHidDevice(nut65Keyboard({ protocolVersion: 12 }));
    const device = new WebHidDevice(fake.asHidDevice());
    expect(device.productName).toBe('NUT65');
    expect([device.vendorId, device.productId]).toEqual([0x342d, 0xe51a]);

    await device.open();
    await device.open();
    expect(device.opened).toBe(true);
    const channel = new CommandChannel(device);
    const response = await channel.send([0x01]);
    expect(response[2]).toBe(12);
    expect(fake.sentReportIds).toEqual([0]);

    channel.dispose();
    await device.close();
    await device.close();
    expect(device.opened).toBe(false);
    expect(device.matches(fake)).toBe(true);
    expect(device.matches({})).toBe(false);
  });

  it('stops delivering reports after unsubscribing', async () => {
    const fake = new FakeHidDevice(nut65Keyboard());
    const device = new WebHidDevice(fake.asHidDevice());
    await device.open();
    const listener = vi.fn();
    const unsubscribe = device.onInputReport(listener);
    await device.sendReport(new Uint8Array(32).fill(1, 0, 1));
    await vi.waitFor(() => expect(listener).toHaveBeenCalledOnce());
    expect(listener.mock.calls[0]?.[0]).toHaveLength(32);
    unsubscribe();
    await device.sendReport(new Uint8Array(32).fill(1, 0, 1));
    await new Promise((resolve) => setTimeout(resolve, 5));
    expect(listener).toHaveBeenCalledOnce();
  });

  it('falls back to a generic name', () => {
    const fake = new FakeHidDevice(nut65Keyboard(), { productName: '' });
    expect(new WebHidDevice(fake.asHidDevice()).productName).toBe('Unknown keyboard');
  });

  it('requests and lists VIA devices', async () => {
    const hid = new FakeHid();
    expect(await requestViaDevice(hid.asHid())).toBeNull();
    expect(hid.requests).toEqual([{ filters: [VIA_DEVICE_FILTER] }]);

    const plain = new FakeHidDevice(nut65Keyboard(), { via: false });
    const via = new FakeHidDevice(nut65Keyboard());
    hid.chooserResult = [plain, via];
    expect((await requestViaDevice(hid.asHid()))?.matches(via)).toBe(true);

    hid.granted = [plain, via];
    const authorised = await getAuthorizedViaDevices(hid.asHid());
    expect(authorised).toHaveLength(1);
    expect(authorised[0]?.matches(via)).toBe(true);
  });
});
