import '@testing-library/jest-dom/vitest';
import { configure } from '@testing-library/svelte';
import { afterEach } from 'vitest';

// A busy machine takes longer than the usual second.
configure({ asyncUtilTimeout: 4000 });

// jsdom does not implement these browser APIs used by the UI.

if (!('ResizeObserver' in globalThis)) {
  class ResizeObserverStub {
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  }
  globalThis.ResizeObserver = ResizeObserverStub as unknown as typeof ResizeObserver;
}

if (typeof HTMLDialogElement !== 'undefined' && !HTMLDialogElement.prototype.showModal) {
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
}

// There it is only so while an element has the focus; in a window it is as long as that has it.
if (typeof document !== 'undefined') document.hasFocus = () => true;

if (typeof Element !== 'undefined') Element.prototype.scrollIntoView ??= () => {};

// Keep tests independent: user definitions are persisted in localStorage.
afterEach(() => {
  localStorage.clear();
});
