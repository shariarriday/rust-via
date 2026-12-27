/** A model of keyboard, by its USB ids. */
interface Model {
  readonly vendorId: number;
  readonly productId: number;
}

const usbId = (id: number) => id.toString(16).padStart(4, '0');

/**
 * What lets the logged-in user open a keyboard on Linux: its settings, its keys for
 * hotkeys, and the virtual keyboard that types for them. The same as
 * udev/70-rust-via.rules, for any model.
 */
export function udevRules({ vendorId, productId }: Model): string {
  const ids = `ATTRS{idVendor}=="${usbId(vendorId)}", ATTRS{idProduct}=="${usbId(productId)}"`;
  return [
    `KERNEL=="hidraw*", SUBSYSTEM=="hidraw", ${ids}, TAG+="uaccess"`,
    `SUBSYSTEM=="input", KERNEL=="event*", ${ids}, TAG+="uaccess"`,
    'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"',
  ].join('\n');
}

/**
 * Where those rules go. Not under the name the packages use, which would replace theirs.
 * They must come before 73-seat-late.rules, which hands out the access.
 */
export const rulesFile = ({ vendorId, productId }: Model): string =>
  `/etc/udev/rules.d/70-rust-via-${usbId(vendorId)}-${usbId(productId)}.rules`;
