import type { KeycodeInfo } from './types';

/**
 * What the keys write with the computer's layout, by keycode: by themselves, and with Shift.
 * A key that puts an accent on the next letter has that accent.
 */
export type Legends = Readonly<Record<string, readonly [plain: string, shifted: string]>>;

/** The ISO key left of Enter is the same one as backslash for the computer. */
const [NUHS, BSLS] = [0x32, 0x31];
/** Keys a US keyboard does not have. */
const ISO = [NUHS, 0x64];

/**
 * A key with what it writes. Its keycode is named after a US keyboard, as in every guide, so
 * the title tells which key that is. In a combination it writes only one thing.
 */
export function inLayout(
  info: KeycodeInfo,
  legends: Legends | null,
  combined = false,
): KeycodeInfo {
  const [plain, shifted] = legends?.[info.code === NUHS ? BSLS : info.code] ?? ['', ''];
  // A letter shows once, as on the key itself.
  const isLetter = shifted === plain.toUpperCase();
  const label = isLetter ? shifted : plain;
  const above = isLetter || !shifted ? undefined : shifted;
  const isIso = ISO.includes(info.code);
  const drawn = isIso ? `ISO ${label}` : label;
  if (!plain || (drawn === info.label && above === info.shifted)) return info;
  const writes = above && !combined ? `${label} and ${above}` : label;
  const which = isIso ? info.title : `${info.title} on a US keyboard`;
  return { ...info, label: drawn, shifted: above, title: `${writes} (${which})` };
}

/** Whether any key that a US keyboard has writes something else. */
export const differs = (infos: Iterable<KeycodeInfo>, legends: Legends | null): boolean =>
  [...infos].some((info) => !ISO.includes(info.code) && inLayout(info, legends) !== info);
