/** How many steps can be undone. */
const MAX_STEPS = 100;

/** What there are buttons and keys for: see `UndoButtons.svelte`. */
export interface Undoable {
  readonly canUndo: boolean;
  readonly canRedo: boolean;
  undo(): unknown;
  redo(): unknown;
}

/**
 * The steps of whoever edits something, to go back and forth. What a step is, is up to what is
 * edited: it has to hold all it takes to get there from the next one.
 */
export class Edits<Step> {
  private past = $state.raw<readonly Step[]>([]);
  private undone = $state.raw<readonly Step[]>([]);
  private passed: (() => void)[] = [];

  get canUndo(): boolean {
    return this.past.length > 0;
  }

  get canRedo(): boolean {
    return this.undone.length > 0;
  }

  /** Something was edited, and this is how it was before. */
  note(before: Step): void {
    this.past = [...this.past, before].slice(-MAX_STEPS);
    this.undone = [];
    this.goOn();
  }

  /** `go` goes to a step, and returns the one that leads back from there. */
  undo(go: (step: Step) => Step): void {
    const last = this.past.at(-1);
    if (last === undefined) return;
    const back = go(last);
    this.past = this.past.slice(0, -1);
    this.undone = [...this.undone, back];
    this.goOn();
  }

  redo(go: (step: Step) => Step): void {
    const last = this.undone.at(-1);
    if (last === undefined) return;
    const back = go(last);
    this.undone = this.undone.slice(0, -1);
    this.past = [...this.past, back];
    this.goOn();
  }

  /**
   * Has every step follow a change that is none itself. Those that lead nowhere since then, as
   * it is like that now, are gone.
   */
  adapt(change: (step: Step) => Step, isNow: (step: Step) => boolean): void {
    this.past = this.past.map(change);
    this.undone = this.undone.map(change);
    while (this.past.length && isNow(this.past.at(-1)!)) this.past = this.past.slice(0, -1);
  }

  /** For when something changes in a way that cannot be undone. */
  forget(): void {
    this.past = [];
    this.undone = [];
    this.goOn();
  }

  /** Whoever offers to undo the last step has to stop once it is not the last any more. */
  onNext(passed: () => void): void {
    this.passed.push(passed);
  }

  private goOn(): void {
    this.passed.splice(0).forEach((passed) => passed());
  }
}
