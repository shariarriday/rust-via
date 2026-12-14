/**
 * Registers the service worker so the app keeps working offline and can be
 * installed as a desktop app from Chrome/Edge.
 */
export function registerServiceWorker(nav: Navigator = navigator): void {
  if (!('serviceWorker' in nav)) return;
  window.addEventListener('load', () => {
    nav.serviceWorker.register('./sw.js').catch((error: unknown) => {
      console.warn('Service worker registration failed:', error);
    });
  });
}

/** localStorage, or null where it is unavailable (privacy modes, tests). */
export function browserStorage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}
