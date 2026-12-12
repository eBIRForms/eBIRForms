/** Wall-clock budget for bringing a target row/part into view (matches prior 40 × 50 ms = 2 s). */
export const REVEAL_BUDGET_MS = 2000;
export const REVEAL_TICK_MS = 50;
/** Ticks to wait after a list scrollToIndex with no scroll movement before falling back to outer scroll. */
export const LIST_NOOP_GRACE_TICKS = 2;
/** Ticks to wait while a list-moved scroll is still settled before allowing one last list re-ask. */
export const LIST_STALLED_REASK_TICKS = 4;
/** Ticks to wait before a card-only reveal may issue its single fallback outer scroll. */
export const CARD_GRACE_TICKS = 2;
/** Maximum list scrollToIndex calls per reveal (initial ask + at most one retry after fallback/stall). */
export const MAX_LIST_ASKS = 2;

export type RevealLastAction = "none" | "list_scroll" | "outer_scroll";

export interface RevealState {
  startedAtMs: number;
  ticks: number;
  lastScrollY: number;
  actionScrollY: number;
  listMovedPage: boolean;
  outerScrollCount: number;
  listAskCount: number;
  lastAction: RevealLastAction;
  ticksSinceAction: number;
  stillTicks: number;
  awaitingOuterMove: boolean;
}

export interface RevealObservation {
  nowMs: number;
  scrollY: number;
  hasRow: boolean;
  hasRef: boolean;
  hasList: boolean;
  listIndex: number;
  partTop: number | undefined;
}

export type RevealStepAction =
  | { kind: "measure" }
  | { kind: "list_scroll"; index: number }
  | { kind: "outer_scroll"; y: number }
  | { kind: "wait" }
  | { kind: "stop" };

export function createRevealState(startedAtMs: number, scrollY: number): RevealState {
  return {
    startedAtMs,
    ticks: 0,
    lastScrollY: scrollY,
    actionScrollY: scrollY,
    listMovedPage: false,
    outerScrollCount: 0,
    listAskCount: 0,
    lastAction: "none",
    ticksSinceAction: 0,
    stillTicks: 0,
    awaitingOuterMove: false,
  };
}

/**
 * Advance the reveal state by one tick and return the action FormPage.tsx should take.
 * Both FormPage.tsx and revealPlan.test.ts call this function directly so loop state
 * transitions are shared and tested without duplication.
 */
export function stepReveal(state: RevealState, obs: RevealObservation): RevealStepAction {
  // Always honor a mounted target first, even if it mounted right at the time budget.
  if (obs.hasRef) return { kind: "measure" };
  if (obs.nowMs - state.startedAtMs >= REVEAL_BUDGET_MS) return { kind: "stop" };

  state.ticks += 1;
  const movingNow = Math.abs(obs.scrollY - state.lastScrollY) > 0.5;
  const movedFromAction = Math.abs(obs.scrollY - state.actionScrollY) > 0.5;
  state.stillTicks = movingNow ? 0 : state.stillTicks + 1;
  state.lastScrollY = obs.scrollY;
  if (state.lastAction !== "none") state.ticksSinceAction += 1;

  if (state.lastAction === "list_scroll" && movedFromAction) {
    state.listMovedPage = true;
  }
  if (state.lastAction === "outer_scroll" && movedFromAction) {
    state.awaitingOuterMove = false;
  }

  // Never fight an actively moving scroll (user scroll, fling, or async outer_scroll settling).
  if (movingNow) return { kind: "wait" };

  // Card-only reveal (row === null): wait grace and scroll at most once, never fighting user movement.
  if (!obs.hasRow) {
    if (
      state.outerScrollCount === 0 &&
      !movedFromAction &&
      obs.partTop !== undefined &&
      state.ticks >= CARD_GRACE_TICKS
    ) {
      state.outerScrollCount += 1;
      state.lastAction = "outer_scroll";
      state.actionScrollY = obs.scrollY;
      state.ticksSinceAction = 0;
      state.awaitingOuterMove = true;
      return { kind: "outer_scroll", y: obs.partTop };
    }
    return { kind: "wait" };
  }

  // Row reveal with a mounted list.
  if (obs.hasList && obs.listIndex >= 0) {
    if (state.lastAction === "none") {
      if (state.listAskCount < MAX_LIST_ASKS) {
        state.listAskCount += 1;
        state.lastAction = "list_scroll";
        state.actionScrollY = obs.scrollY;
        state.ticksSinceAction = 0;
        return { kind: "list_scroll", index: obs.listIndex };
      }
      return { kind: "wait" };
    }

    if (state.lastAction === "outer_scroll") {
      // Wait for an async outer_scroll position update before recording the next askScrollY,
      // unless grace has elapsed (e.g. outer scroll was already at partTop).
      if (state.awaitingOuterMove && state.ticksSinceAction < LIST_NOOP_GRACE_TICKS) {
        return { kind: "wait" };
      }
      if (state.listAskCount < MAX_LIST_ASKS) {
        state.awaitingOuterMove = false;
        state.listAskCount += 1;
        state.lastAction = "list_scroll";
        state.actionScrollY = obs.scrollY;
        state.ticksSinceAction = 0;
        return { kind: "list_scroll", index: obs.listIndex };
      }
      return { kind: "wait" };
    }

    // lastAction === "list_scroll"
    if (state.listMovedPage) {
      // Once the list moved the page, NEVER fall back to outer_scroll to partTop.
      // Wait for the row to mount; if scroll stays completely still past the stall window,
      // allow at most one more list_scroll within MAX_LIST_ASKS.
      if (state.stillTicks >= LIST_STALLED_REASK_TICKS && state.listAskCount < MAX_LIST_ASKS) {
        state.listAskCount += 1;
        state.actionScrollY = obs.scrollY;
        state.ticksSinceAction = 0;
        state.stillTicks = 0;
        return { kind: "list_scroll", index: obs.listIndex };
      }
      return { kind: "wait" };
    }

    // List ask has not moved the page yet: wait grace, then fall back to outer_scroll once.
    if (state.ticksSinceAction < LIST_NOOP_GRACE_TICKS) {
      return { kind: "wait" };
    }
    if (obs.partTop !== undefined && state.outerScrollCount === 0) {
      state.outerScrollCount += 1;
      state.lastAction = "outer_scroll";
      state.actionScrollY = obs.scrollY;
      state.ticksSinceAction = 0;
      state.awaitingOuterMove = true;
      return { kind: "outer_scroll", y: obs.partTop };
    }
    return { kind: "wait" };
  }

  // Row reveal without a list yet: outer-scroll at most once, and never fight user movement.
  if (state.outerScrollCount === 0 && !movedFromAction && obs.partTop !== undefined) {
    state.outerScrollCount += 1;
    state.lastAction = "outer_scroll";
    state.actionScrollY = obs.scrollY;
    state.ticksSinceAction = 0;
    state.awaitingOuterMove = true;
    return { kind: "outer_scroll", y: obs.partTop };
  }
  return { kind: "wait" };
}
