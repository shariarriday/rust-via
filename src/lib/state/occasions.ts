import type { Attachment } from 'svelte/attachments';

/** Who keeps what is edited: see `ProfilesStore`. */
interface Keeper {
  /**
   * The user is typing something, which may mean something else once it is whole. Some of it
   * `startsItself` once it is saved, without anybody pressing a key for it.
   */
  hold(startsItself: boolean): void;
  /** What there is by now is meant. */
  done(): Promise<void>;
}

const TYPED = 'textarea, input:not([type="checkbox"], [type="radio"], [type="file"])';
/** Each time the user lets go of one of these, it is meant. */
const SET = 'input:is([type="range"], [type="color"])';

/**
 * Decides when edits are saved, for everything inside an element. Half a command must not run,
 * so what is typed is saved when its entry is left: the focus goes elsewhere, its line is folded,
 * or this tab is. Anything else that changes is a choice, and is meant at once, unless there is
 * something typed beside it that is not.
 *
 * To look at another window is not to leave an entry, and neither is a click beside its fields.
 * The app itself adds what the window does: see `ProfilesStore.lookAway`.
 */
export const occasions =
  (keeper: Keeper): Attachment<HTMLElement> =>
  (root) => {
    /** Where the user is typing: an entry, or a field that is by itself. */
    let place: Element | null = null;
    /** Where the mouse went down last, as a click may take the focus to nowhere. */
    let pressed: EventTarget | null = null;

    const end = () => {
      place = null;
      void keeper.done();
    };
    const goTo = (to: EventTarget | null) => {
      if (place && !(to instanceof Node && place.contains(to))) end();
    };
    const begin = (event: Event) => {
      const { target } = event;
      if (!(target instanceof Element) || !target.matches(TYPED)) return;
      if (event instanceof KeyboardEvent && event.key === 'Tab') return;
      goTo(target);
      place = target.closest('[data-form]') ?? target;
      keeper.hold(target.closest('[data-starts-itself]') !== null);
    };

    const gone = new AbortController();
    const { signal } = gone;
    // Before the field itself hears of it, and what it changes is taken for a choice. Recording
    // takes the keys, so that there is no other event.
    root.addEventListener('keydown', begin, { capture: true, signal });
    root.addEventListener('input', begin, { capture: true, signal });
    root.addEventListener(
      'focusout',
      ({ relatedTarget }) => {
        // The window has lost the focus, and the field has it again when the user is back.
        if (!relatedTarget && !document.hasFocus()) return;
        goTo(relatedTarget ?? pressed);
      },
      { signal },
    );
    // Not every browser gives the focus to a button that is clicked, and after a click on a blank
    // spot nothing has it that could lose it.
    document.addEventListener('pointerdown', ({ target }) => (pressed = target), {
      capture: true,
      signal,
    });
    document.addEventListener('keydown', () => (pressed = null), { capture: true, signal });
    document.addEventListener('click', ({ target }) => goTo(target), { capture: true, signal });
    document.addEventListener('focusin', ({ target }) => goTo(target), { signal });
    root.addEventListener('submit', end, { signal });
    root.addEventListener(
      'change',
      ({ target }) => target instanceof Element && target.matches(SET) && end(),
      { signal },
    );
    return () => {
      gone.abort();
      end();
    };
  };
