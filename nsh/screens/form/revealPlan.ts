export const REVEAL_MAX_TRIES = 40;
/** Ticks to wait after a list scrollToIndex when the outer scroll has not moved before falling back to outer scroll. */
export const LIST_NOOP_GRACE_TICKS = 2;
/** Ticks to wait after a list scrollToIndex that DID move the outer scroll so a slow-mounting row is not undone. */
export const LIST_MOVED_WAIT_TICKS = 4;

export type RevealLastAction = "none" | "list_scroll" | "outer_scroll";

export interface RevealStepInput {
  hasRow: boolean;
  hasRef: boolean;
  hasList: boolean;
  listIndex: number;
  lastAction: RevealLastAction;
  partTop: number | undefined;
  /** Whether the outer scroll position changed since the last `list_scroll`. */
  movedSinceAsk: boolean;
  /** Ticks elapsed since the last `list_scroll` (1 on the first tick after it). */
  ticksSinceAsk: number;
}

export type RevealStepAction =
  | { kind: "measure" }
  | { kind: "list_scroll"; index: number }
  | { kind: "outer_scroll"; y: number }
  | { kind: "wait" };

/**
 * Decide what one tick of FormPage's reveal loop should do while bringing a target into view.
 * When a row is not yet materialized, try its part's list scrollToIndex first. Then wait based
 * on evidence from the outer scroll position:
 * - if the outer scroll moved since the ask, the list is working: wait up to LIST_MOVED_WAIT_TICKS
 *   without issuing an outer scroll;
 * - if the outer scroll did not move after LIST_NOOP_GRACE_TICKS, fall back to outer scroll to
 *   the part's top, then ask the list again on the following tick so deep rows in a long part
 *   are reached once the part is in view.
 */
export function nextRevealStep(input: RevealStepInput): RevealStepAction {
  if (input.hasRef) return { kind: "measure" };
  if (!input.hasRow) return { kind: "wait" };
  if (input.hasList && input.listIndex >= 0) {
    if (input.lastAction !== "list_scroll") {
      return { kind: "list_scroll", index: input.listIndex };
    }
    const waitBudget = input.movedSinceAsk ? LIST_MOVED_WAIT_TICKS : LIST_NOOP_GRACE_TICKS;
    if (input.ticksSinceAsk < waitBudget) {
      return { kind: "wait" };
    }
    if (input.partTop !== undefined) {
      return { kind: "outer_scroll", y: input.partTop };
    }
    return { kind: "wait" };
  }
  if (input.partTop !== undefined) {
    return { kind: "outer_scroll", y: input.partTop };
  }
  return { kind: "wait" };
}
