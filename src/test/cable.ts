import type { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { Command } from '$lib/via/constants';

/**
 * Has the cable pulled at one of the writes to the macro memory of a keyboard, counted from 1,
 * once `arrived` bytes of it are there. The keyboard does not answer that any more.
 */
export function pullCable(
  device: SimulatedKeyboard,
  at: number,
  arrived: number,
  unplug: () => unknown,
): void {
  const send = device.sendReport.bind(device);
  let writes = 0;
  device.sendReport = async (report) => {
    if (report[0] !== Command.MacroSetBuffer || ++writes !== at) return send(report);
    device.sendReport = send;
    const part = report.slice();
    part[3] = Math.min(arrived, part[3] ?? 0);
    void send(part);
    unplug();
    throw new Error('The cable was pulled.');
  };
}

/** What the firmware would type for a macro; null when it plays none. */
export function played(device: SimulatedKeyboard, index = 0): string | null {
  const bytes = device.macroBytes;
  if (bytes.at(-1) !== 0) return null;
  return String.fromCharCode(...bytes).split('\0')[index] ?? '';
}
