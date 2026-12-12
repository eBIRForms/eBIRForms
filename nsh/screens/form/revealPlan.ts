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
/** Default viewport height (pt) used to step outer scroll when a far card's top is unknown. */
export const DEFAULT_VIEW_HEIGHT = 600;

export interface RevealIdentity {
  seq: number;
  fromPreview?: boolean;
}

/**
 * Decide whether an incoming reveal may replace the currently running reveal.
 * A preview-initiated reveal is never cancelled by a later non-preview reveal while running;
 * a newer preview reveal always wins.
 */
export function shouldAcceptReveal(
  active: RevealIdentity | null,
  incoming: { fromPreview?: boolean },
): boolean {
  if (active && active.fromPreview && !incoming.fromPreview) return false;
  return true;
}

export type RevealLastAction = "none" | "list_scroll" | "outer_scroll";

export interface RevealState {
  startedAtMs: number;
  ticks: number;
  lastScrollY: number;
  actionScrollY: number;
  listMovedPage: boolean;
  outerScrollCount: number;
  unknownStepCount: number;
  unknownStepping: boolean;
  reachedEnd: boolean;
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
  viewHeight?: number;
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
    unknownStepCount: 0,
    unknownStepping: false,
    reachedEnd: false,
    listAskCount: 0,
    lastAction: "none",
    ticksSinceAction: 0,
    stillTicks: 0,
    awaitingOuterMove: false,
  };
}

function stepDownWhenPartTopUnknown(
  state: RevealState,
  obs: RevealObservation,
  movedFromAction: boolean,
): RevealStepAction {
  if (state.reachedEnd) return { kind: "wait" };
  if (state.unknownStepping) {
    if (state.ticksSinceAction < LIST_NOOP_GRACE_TICKS) return { kind: "wait" };
    if (!movedFromAction) {
      state.reachedEnd = true;
      state.unknownStepping = false;
      return { kind: "wait" };
    }
  }
  const stride = Math.max(1, obs.viewHeight && obs.viewHeight > 0 ? obs.viewHeight : DEFAULT_VIEW_HEIGHT);
  state.unknownStepCount += 1;
  state.unknownStepping = true;
  state.lastAction = "outer_scroll";
  state.actionScrollY = obs.scrollY;
  state.ticksSinceAction = 0;
  state.awaitingOuterMove = true;
  return { kind: "outer_scroll", y: obs.scrollY + stride };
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

  // Card-only reveal (row === null): wait grace and scroll at most once when partTop is known,
  // or step down one viewport per grace period while partTop is unknown.
  if (!obs.hasRow) {
    if (obs.partTop === undefined) {
      if (state.unknownStepCount === 0 && (movedFromAction || state.ticks < CARD_GRACE_TICKS)) {
        return { kind: "wait" };
      }
      return stepDownWhenPartTopUnknown(state, obs, movedFromAction);
    }
    state.unknownStepping = false;
    if (
      state.outerScrollCount === 0 &&
      (!movedFromAction || state.unknownStepCount > 0) &&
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
      if (state.unknownStepping && obs.partTop === undefined) {
        return stepDownWhenPartTopUnknown(state, obs, movedFromAction);
      }
      if (state.unknownStepping && obs.partTop !== undefined) {
        state.unknownStepping = false;
        if (state.outerScrollCount === 0) {
          state.outerScrollCount += 1;
          state.lastAction = "outer_scroll";
          state.actionScrollY = obs.scrollY;
          state.ticksSinceAction = 0;
          state.awaitingOuterMove = true;
          return { kind: "outer_scroll", y: obs.partTop };
        }
      }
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

    // List ask has not moved the page yet: wait grace, then fall back to outer_scroll once
    // (or step down one viewport per grace period while partTop is unknown).
    if (state.ticksSinceAction < LIST_NOOP_GRACE_TICKS) {
      return { kind: "wait" };
    }
    if (obs.partTop === undefined) {
      return stepDownWhenPartTopUnknown(state, obs, movedFromAction);
    }
    if (state.outerScrollCount === 0) {
      state.outerScrollCount += 1;
      state.lastAction = "outer_scroll";
      state.actionScrollY = obs.scrollY;
      state.ticksSinceAction = 0;
      state.awaitingOuterMove = true;
      return { kind: "outer_scroll", y: obs.partTop };
    }
    return { kind: "wait" };
  }

  // Row reveal without a list yet: if partTop is unknown, step down one viewport per grace period
  // until layout reports it or the end is reached; once known, outer-scroll at most once.
  if (obs.partTop === undefined) {
    if (state.unknownStepCount === 0 && movedFromAction) return { kind: "wait" };
    return stepDownWhenPartTopUnknown(state, obs, movedFromAction);
  }
  state.unknownStepping = false;
  if (state.outerScrollCount === 0 && (!movedFromAction || state.unknownStepCount > 0)) {
    state.outerScrollCount += 1;
    state.lastAction = "outer_scroll";
    state.actionScrollY = obs.scrollY;
    state.ticksSinceAction = 0;
    state.awaitingOuterMove = true;
    return { kind: "outer_scroll", y: obs.partTop };
  }
  return { kind: "wait" };
}
