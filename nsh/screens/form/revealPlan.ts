export const REVEAL_MAX_TRIES = 40;

export interface RevealStepInput {
  hasRow: boolean;
  hasRef: boolean;
  hasList: boolean;
  listIndex: number;
  askedList: boolean;
  partTop: number | undefined;
}

export type RevealStepAction =
  | { kind: "measure" }
  | { kind: "list_scroll"; index: number }
  | { kind: "outer_scroll"; y: number }
  | { kind: "wait" };

/**
 * Decide what one tick of FormPage's reveal loop should do while bringing a target into view.
 * When a row is not yet materialized, try its part's list scrollToIndex once; if the row is
 * still missing on later ticks (for instance when scrollToIndex on a viewport="parent" list
 * does not move the outer scroll), fall back to scrolling the outer scroll container to the
 * part's top so the list enters the viewport and materializes the row.
 */
export function nextRevealStep(input: RevealStepInput): RevealStepAction {
  if (input.hasRef) return { kind: "measure" };
  if (input.hasRow && input.hasList && input.listIndex >= 0 && !input.askedList) {
    return { kind: "list_scroll", index: input.listIndex };
  }
  if (input.hasRow && input.partTop !== undefined) {
    return { kind: "outer_scroll", y: input.partTop };
  }
  return { kind: "wait" };
}
