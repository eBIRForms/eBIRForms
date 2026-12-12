export const REVEAL_MAX_TRIES = 40;

export type RevealLastAction = "none" | "list_scroll" | "outer_scroll";

export interface RevealStepInput {
  hasRow: boolean;
  hasRef: boolean;
  hasList: boolean;
  listIndex: number;
  lastAction: RevealLastAction;
  partTop: number | undefined;
}

export type RevealStepAction =
  | { kind: "measure" }
  | { kind: "list_scroll"; index: number }
  | { kind: "outer_scroll"; y: number }
  | { kind: "wait" };

/**
 * Decide what one tick of FormPage's reveal loop should do while bringing a target into view.
 * When a row is not yet materialized, try its part's list scrollToIndex; if the row is still
 * missing on the next tick (for instance when scrollToIndex on an offscreen viewport="parent"
 * list does not move the outer scroll), fall back to scrolling the outer scroll container to
 * the part's top, then ask the list again on the following tick so deep rows inside a long
 * part are reached once the part is in view. Never issues two outer scrolls in a row without
 * a list ask between when a list exists.
 */
export function nextRevealStep(input: RevealStepInput): RevealStepAction {
  if (input.hasRef) return { kind: "measure" };
  if (input.hasRow && input.hasList && input.listIndex >= 0 && input.lastAction !== "list_scroll") {
    return { kind: "list_scroll", index: input.listIndex };
  }
  if (input.hasRow && input.partTop !== undefined && (!input.hasList || input.listIndex < 0 || input.lastAction === "list_scroll")) {
    return { kind: "outer_scroll", y: input.partTop };
  }
  return { kind: "wait" };
}
