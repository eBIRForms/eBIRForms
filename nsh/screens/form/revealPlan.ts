/** Wall-clock budget per phase for bringing a target row/part into view (matches prior 40 × 50 ms = 2 s). */
export const REVEAL_BUDGET_MS = 2000;
/** Hard wall-clock cap across all phases (stepping + row mount + re-aims). */
export const REVEAL_MAX_TOTAL_MS = 6000;
export const REVEAL_TICK_MS = 50;
/** Ticks to wait after a list scrollToIndex with no scroll movement before falling back to outer scroll. */
export const LIST_NOOP_GRACE_TICKS = 2;
/** Ticks to wait while a list-moved scroll is still settled before allowing one last list re-ask. */
export const LIST_STALLED_REASK_TICKS = 4;
/** Ticks to wait before a card-only reveal may issue its single fallback outer scroll. */
export const CARD_GRACE_TICKS = 2;
/** Maximum list scrollToIndex calls per layout position (initial ask + at most one retry after fallback/stall). */
export const MAX_LIST_ASKS = 2;
/** Maximum bounded outer_scroll re-aims when partTop shifts after layout expansion. */
export const MAX_OUTER_REAIMS = 3;
/** Minimum partTop shift (pt) required to justify an outer_scroll re-aim. */
export const OUTER_REAIM_EPSILON = 4;
/** Maximum times a budget-stopped reveal may re-arm on late list/row mount. */
export const MAX_REVEAL_REARMS = 2;
/** Maximum wall-clock window after a budget stop during which a late list/row mount may re-arm the reveal. */
export const REVEAL_REARM_WINDOW_MS = 3000;
/** Default viewport height (pt) used to step outer scroll when a far card's top is unknown. */
export const DEFAULT_VIEW_HEIGHT = 600;
/** Tolerance (pt) when matching an offset a reveal scroll requested. */
export const REVEAL_SCROLL_TOLERANCE = 2;

export interface RevealScrollRequest {
  from: number;
  askedY: number;
}

export interface RevealListAsk {
  lastY: number;
  stillTicks: number;
}

/** Scroll movement the reveal itself caused: a targeted outer/row scroll, or a list ask that can move the outer page. */
export interface RevealScrollOwnership {
  target?: RevealScrollRequest;
  listAsk?: RevealListAsk;
}

export interface RevealScrollObservation {
  y: number;
  contentHeight: number;
  viewportHeight: number;
  layoutVersion: number;
}

export function noteRevealTargetScroll(ownership: RevealScrollOwnership, from: number, askedY: number) {
  ownership.target = Math.abs(askedY - from) <= REVEAL_SCROLL_TOLERANCE ? undefined : { from, askedY };
  ownership.listAsk = undefined;
}

export function noteRevealListAsk(ownership: RevealScrollOwnership, y: number) {
  ownership.target = undefined;
  ownership.listAsk = { lastY: y, stillTicks: 0 };
}

/** Exact user input (drag, wheel, or a scroll key) owns even a move that a list ask also caused. */
export function noteExplicitUserScroll(ownership: RevealScrollOwnership) {
  ownership.target = undefined;
  ownership.listAsk = undefined;
}

/** A list ask owns movement only until the row mounts or the offset has stayed still for the list no-op grace. */
export function advanceRevealListAsk(ownership: RevealScrollOwnership, y: number, rowMounted: boolean) {
  const ask = ownership.listAsk;
  if (!ask) return;
  if (rowMounted) {
    ownership.listAsk = undefined;
    return;
  }
  if (Math.abs(y - ask.lastY) <= 0.5) {
    ask.stillTicks += 1;
  } else {
    ask.lastY = y;
    ask.stillTicks = 0;
  }
  if (ask.stillTicks >= LIST_NOOP_GRACE_TICKS) ownership.listAsk = undefined;
}

export function clampedScrollTarget(askedY: number, contentHeight: number, viewportHeight: number): number {
  return Math.max(0, Math.min(askedY, contentHeight - viewportHeight));
}

export function revealScrollTargetReached(request: RevealScrollRequest, obs: RevealScrollObservation): boolean {
  return Math.abs(obs.y - clampedScrollTarget(request.askedY, obs.contentHeight, obs.viewportHeight)) <= REVEAL_SCROLL_TOLERANCE;
}

/** What an offset change means for a reveal: its own clamped scroll, layout movement, a user scroll, or no move. */
export function classifyScrollOffsetChange(
  previous: RevealScrollObservation,
  next: RevealScrollObservation,
  ownership: RevealScrollOwnership | undefined,
): "still" | "reveal" | "layout" | "user" {
  if (Math.abs(next.y - previous.y) <= 0.5) return "still";
  if (ownership?.listAsk) return "reveal";
  const request = ownership?.target;
  if (request) {
    const target = clampedScrollTarget(request.askedY, next.contentHeight, next.viewportHeight);
    if (Math.abs(next.y - target) <= REVEAL_SCROLL_TOLERANCE) return "reveal";
    const direction = Math.sign(target - request.from);
    if (
      direction !== 0 &&
      (next.y - request.from) * direction >= -REVEAL_SCROLL_TOLERANCE &&
      (target - next.y) * direction >= -REVEAL_SCROLL_TOLERANCE
    ) {
      return "reveal";
    }
  }
  if (
    Math.abs(next.contentHeight - previous.contentHeight) > 0.5 ||
    Math.abs(next.viewportHeight - previous.viewportHeight) > 0.5 ||
    next.layoutVersion !== previous.layoutVersion
  ) {
    return "layout";
  }
  return "user";
}

export interface StoppedReveal {
  seq: number;
  part: number;
  row: string | null;
  stoppedAtMs: number;
  rearms: number;
}

export function canRearmStoppedReveal(
  pending: StoppedReveal | null,
  opts: {
    currentSeq: number | undefined;
    nowMs: number;
    matchPart?: number;
    matchRow?: string;
  },
): boolean {
  if (!pending) return false;
  if (opts.currentSeq !== pending.seq) return false;
  if (pending.rearms >= MAX_REVEAL_REARMS) return false;
  if (opts.nowMs - pending.stoppedAtMs > REVEAL_REARM_WINDOW_MS) return false;
  const matchesRow = opts.matchRow !== undefined && pending.row === opts.matchRow;
  const matchesPart = opts.matchPart !== undefined && pending.part === opts.matchPart;
  // A row reveal re-arms only on the row itself: a list mount elsewhere in
  // the same part must not jump the page to a row it does not carry.
  if (pending.row !== null) return matchesRow;
  return matchesRow || matchesPart;
}

export type RevealLastAction = "none" | "list_scroll" | "outer_scroll";

export interface RevealState {
  startedAtMs: number;
  phaseStartedAtMs: number;
  sawPartTop: boolean;
  sawList: boolean;
  ticks: number;
  lastScrollY: number;
  actionScrollY: number;
  listMovedPage: boolean;
  outerScrollCount: number;
  outerReaimCount: number;
  lastOuterTargetY: number | undefined;
  unknownStepCount: number;
  unknownStepping: boolean;
  reachedEnd: boolean;
  listAskCount: number;
  lastAction: RevealLastAction;
  ticksSinceAction: number;
  stillTicks: number;
  awaitingOuterMove: boolean;
  stoppedByUser: boolean;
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
  /** True when the user explicitly scrolled away during this reveal. */
  userScrolled?: boolean;
}

export type RevealStepAction =
  | { kind: "measure" }
  | { kind: "list_scroll"; index: number }
  | { kind: "outer_scroll"; y: number }
  | { kind: "wait" }
  | { kind: "stop"; reason?: "budget" | "user_scroll" };

export function createRevealState(startedAtMs: number, scrollY: number): RevealState {
  return {
    startedAtMs,
    phaseStartedAtMs: startedAtMs,
    sawPartTop: false,
    sawList: false,
    ticks: 0,
    lastScrollY: scrollY,
    actionScrollY: scrollY,
    listMovedPage: false,
    outerScrollCount: 0,
    outerReaimCount: 0,
    lastOuterTargetY: undefined,
    unknownStepCount: 0,
    unknownStepping: false,
    reachedEnd: false,
    listAskCount: 0,
    lastAction: "none",
    ticksSinceAction: 0,
    stillTicks: 0,
    awaitingOuterMove: false,
    stoppedByUser: false,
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

function issueOuterScroll(state: RevealState, obs: RevealObservation, y: number, isReaim: boolean): RevealStepAction {
  if (isReaim) {
    state.outerReaimCount += 1;
    // After layout shifts partTop, grant one fresh list ask at the new scroll position.
    if (state.listAskCount >= MAX_LIST_ASKS) state.listAskCount = MAX_LIST_ASKS - 1;
    state.listMovedPage = false;
  } else {
    state.outerScrollCount += 1;
  }
  state.lastOuterTargetY = y;
  state.lastAction = "outer_scroll";
  state.actionScrollY = obs.scrollY;
  state.ticksSinceAction = 0;
  state.stillTicks = 0;
  state.awaitingOuterMove = true;
  return { kind: "outer_scroll", y };
}

function canReaimOuter(state: RevealState, obs: RevealObservation): boolean {
  return (
    obs.partTop !== undefined &&
    state.lastOuterTargetY !== undefined &&
    Math.abs(obs.partTop - state.lastOuterTargetY) > OUTER_REAIM_EPSILON &&
    state.outerReaimCount < MAX_OUTER_REAIMS
  );
}

/**
 * Advance the reveal state by one tick and return the action FormPage.tsx should take.
 * Both FormPage.tsx and revealPlan.test.ts call this function directly so loop state
 * transitions are shared and tested without duplication.
 */
export function stepReveal(state: RevealState, obs: RevealObservation): RevealStepAction {
  // Always honor a mounted target first, even if it mounted right at the time budget.
  if (obs.hasRef) return { kind: "measure" };

  if (obs.userScrolled) {
    state.stoppedByUser = true;
    return { kind: "stop", reason: "user_scroll" };
  }

  // Fresh row-phase budget when partTop first resolves or the part's List first mounts after reveal start.
  const hasMountedList = obs.hasList && obs.listIndex >= 0;
  if (!state.sawPartTop && obs.partTop !== undefined) {
    state.sawPartTop = true;
    if (state.ticks > 0) state.phaseStartedAtMs = obs.nowMs;
  }
  if (!state.sawList && hasMountedList) {
    state.sawList = true;
    if (state.ticks > 0) state.phaseStartedAtMs = obs.nowMs;
  }

  if (
    obs.nowMs - state.phaseStartedAtMs >= REVEAL_BUDGET_MS ||
    obs.nowMs - state.startedAtMs >= REVEAL_MAX_TOTAL_MS
  ) {
    return { kind: "stop", reason: "budget" };
  }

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

  // Card-only reveal (row === null): wait grace and scroll once when partTop is known,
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
      return issueOuterScroll(state, obs, obs.partTop, false);
    }
    if (state.outerScrollCount > 0 && state.ticksSinceAction >= LIST_NOOP_GRACE_TICKS && canReaimOuter(state, obs)) {
      return issueOuterScroll(state, obs, obs.partTop, true);
    }
    return { kind: "wait" };
  }

  // Row reveal with a mounted list.
  if (hasMountedList) {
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
          return issueOuterScroll(state, obs, obs.partTop, false);
        }
      }
      // Wait for an async outer_scroll position update before recording the next askScrollY,
      // unless grace has elapsed (e.g. outer scroll was already at partTop).
      if (state.awaitingOuterMove && state.ticksSinceAction < LIST_NOOP_GRACE_TICKS) {
        return { kind: "wait" };
      }
      if (canReaimOuter(state, obs)) {
        return issueOuterScroll(state, obs, obs.partTop!, true);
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

    // List ask has not moved the page yet: wait grace, then fall back to outer_scroll
    // (or step down one viewport per grace period while partTop is unknown, or re-aim if partTop shifted).
    if (state.ticksSinceAction < LIST_NOOP_GRACE_TICKS) {
      return { kind: "wait" };
    }
    if (obs.partTop === undefined) {
      return stepDownWhenPartTopUnknown(state, obs, movedFromAction);
    }
    if (state.outerScrollCount === 0) {
      return issueOuterScroll(state, obs, obs.partTop, false);
    }
    if (canReaimOuter(state, obs)) {
      return issueOuterScroll(state, obs, obs.partTop, true);
    }
    return { kind: "wait" };
  }

  // Row reveal without a list yet: if partTop is unknown, step down one viewport per grace period
  // until layout reports it or the end is reached; once known, outer-scroll and re-aim if layout shifts.
  if (obs.partTop === undefined) {
    if (state.unknownStepCount === 0 && movedFromAction) return { kind: "wait" };
    return stepDownWhenPartTopUnknown(state, obs, movedFromAction);
  }
  state.unknownStepping = false;
  if (state.outerScrollCount === 0 && (!movedFromAction || state.unknownStepCount > 0)) {
    return issueOuterScroll(state, obs, obs.partTop, false);
  }
  if (state.outerScrollCount > 0 && state.ticksSinceAction >= LIST_NOOP_GRACE_TICKS && canReaimOuter(state, obs)) {
    return issueOuterScroll(state, obs, obs.partTop, true);
  }
  return { kind: "wait" };
}
