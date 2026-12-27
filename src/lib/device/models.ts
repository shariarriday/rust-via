import { vendorProductId } from '$lib/definition/types';
import { GenericKeyboard, type KeyboardModel } from './model';
import { Nut65 } from './nut65';

/** Keyboards the app knows more about than their VIA definition says. Add new ones here. */
const MODELS: ReadonlyMap<number, KeyboardModel> = new Map([
  [vendorProductId(0x342d, 0xe51a), new Nut65()],
]);

const GENERIC = new GenericKeyboard();

export function modelOf(vendorId: number, productId: number): KeyboardModel {
  return MODELS.get(vendorProductId(vendorId, productId)) ?? GENERIC;
}
