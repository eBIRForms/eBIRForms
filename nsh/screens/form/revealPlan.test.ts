import { expect, test } from "nsh/test";
import {
  advanceRevealListAsk,
  canRearmStoppedReveal,
  createRevealState,
  MAX_LIST_ASKS,
  MAX_OUTER_REAIMS,
  MAX_REVEAL_REARMS,
  REVEAL_BUDGET_MS,
  REVEAL_MAX_TOTAL_MS,
  classifyScrollOffsetChange,
  clampedScrollTarget,
  noteExplicitUserScroll,
  noteRevealListAsk,
  REVEAL_REARM_WINDOW_MS,
  REVEAL_TICK_MS,
  stepReveal,
  type RevealStepAction,
  type StoppedReveal,
} from "./revealPlan";

interface DriverResult {
  elapsedMs: number;
  actions: RevealStepAction[];
  listScrolls: number[];
  outerScrolls: number[];
  rowScrolled: boolean;
  highlighted: boolean;
}

/**
 * Thin harness that drives the exact createRevealState/stepReveal state machine
 * used by FormPage.tsx, without duplicating any reveal state transitions.
 */
function driveReveal(opts: {
  hasRow?: boolean;
  initialHasRef: boolean;
  hasList: boolean;
  listIndex: number;
  partTop: number | undefined;
  viewHeight?: number;
  initialScrollY?: number;
  tickMs?: number;
  /** Optional per-tick environment hook (e.g. user scrolling, fling deceleration, delayed mount). */
  onTick?: (
    tick: number,
    nowMs: number,
    env: { scrollY: number; hasRef: boolean; hasList: boolean; partTop: number | undefined; userScrolled: boolean },
  ) => void;
  onListScroll?: (
    callNum: number,
    env: { scrollY: number; partInView: boolean; hasList: boolean; partTop: number | undefined },
  ) => { scrollDelayTicks?: number; newScrollY?: number; mountAfterTicks?: number | null };
  onOuterScroll?: (
    callNum: number,
    y: number,
    env: { scrollY: number; partTop: number | undefined },
  ) => { scrollDelayTicks?: number; newScrollY?: number; partInView?: boolean; hasRef?: boolean; hasList?: boolean; partTop?: number };
}): DriverResult {
  const tickMs = opts.tickMs ?? REVEAL_TICK_MS;
  const env = {
    scrollY: opts.initialScrollY ?? 0,
    hasRef: opts.initialHasRef,
    hasList: opts.hasList,
    partInView: opts.initialHasRef,
    partTop: opts.partTop,
    userScrolled: false,
  };
  let nowMs = 0;
  const state = createRevealState(nowMs, env.scrollY);
  const actions: RevealStepAction[] = [];
  const listScrolls: number[] = [];
  const outerScrolls: number[] = [];
  let pendingScroll: { inTicks: number; y: number } | null = null;
  let pendingMountIn: number | null = null;
  let rowScrolled = false;
  let highlighted = false;

  for (let tick = 1; tick <= 200; tick++) {
    nowMs += tickMs;
    if (pendingScroll) {
      pendingScroll.inTicks -= 1;
      if (pendingScroll.inTicks <= 0) {
        env.scrollY = pendingScroll.y;
        pendingScroll = null;
      }
    }
    if (pendingMountIn !== null) {
      pendingMountIn -= 1;
      if (pendingMountIn <= 0) {
        env.hasRef = true;
        pendingMountIn = null;
      }
    }
    opts.onTick?.(tick, nowMs, env);

    const step = stepReveal(state, {
      nowMs,
      scrollY: env.scrollY,
      hasRow: opts.hasRow ?? true,
      hasRef: env.hasRef,
      hasList: env.hasList,
      listIndex: env.hasList ? opts.listIndex : -1,
      partTop: env.partTop,
      viewHeight: opts.viewHeight,
      userScrolled: env.userScrolled,
    });
    actions.push(step);
    if (step.kind === "stop") break;
    if (step.kind === "measure") {
      rowScrolled = true;
      highlighted = true;
      break;
    }
    if (step.kind === "list_scroll") {
      listScrolls.push(step.index);
      const res = opts.onListScroll?.(listScrolls.length, env);
      if (res) {
        if (res.newScrollY !== undefined) {
          if ((res.scrollDelayTicks ?? 0) > 0) {
            pendingScroll = { inTicks: res.scrollDelayTicks!, y: res.newScrollY };
          } else {
            env.scrollY = res.newScrollY;
          }
        }
        if (res.mountAfterTicks !== undefined) pendingMountIn = res.mountAfterTicks;
      }
    } else if (step.kind === "outer_scroll") {
      outerScrolls.push(step.y);
      const res = opts.onOuterScroll?.(outerScrolls.length, step.y, env);
      if (res) {
        if (res.partInView !== undefined) env.partInView = res.partInView;
        if (res.hasRef !== undefined) env.hasRef = res.hasRef;
        if (res.hasList !== undefined) env.hasList = res.hasList;
        if (res.partTop !== undefined) env.partTop = res.partTop;
        if (res.newScrollY !== undefined) {
          if ((res.scrollDelayTicks ?? 0) > 0) {
            pendingScroll = { inTicks: res.scrollDelayTicks!, y: res.newScrollY };
          } else {
            env.scrollY = res.newScrollY;
          }
        }
      }
    }
  }
  return { elapsedMs: nowMs, actions, listScrolls, outerScrolls, rowScrolled, highlighted };
}

test("target already in view: measures immediately with no outer scroll or list scroll", () => {
  const res = driveReveal({
    initialHasRef: true,
    hasList: true,
    listIndex: 1,
    partTop: 1850,
  });
  expect(res.listScrolls).toEqual([]);
  expect(res.outerScrolls).toEqual([]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("slow mount after a moving list (400 ms / 8 ticks): never snaps back with outer_scroll", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 60,
    partTop: 1200,
    initialScrollY: 100,
    onListScroll: () => ({ newScrollY: 4200, mountAfterTicks: 8 }),
  });
  expect(res.outerScrolls).toEqual([]);
  expect(res.listScrolls.length).toBeLessThanOrEqual(MAX_LIST_ASKS);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("folded part where first list ask is a no-op: waits grace, outer scrolls once, then brings row into view and highlights it", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 1,
    partTop: 2100,
    initialScrollY: 50,
    onListScroll: (_call, env) =>
      env.partInView ? { newScrollY: 2150, mountAfterTicks: 1 } : { mountAfterTicks: null },
    onOuterScroll: (_call, y) => ({ partInView: true, newScrollY: y }),
  });
  expect(res.outerScrolls).toEqual([2100]);
  expect(res.listScrolls).toEqual([1, 1]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("deep row index 60 with async outer-scroll event: waits for async scroll, re-asks list once, mounts 3 ticks later with exactly one outer scroll", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 60,
    partTop: 2100,
    initialScrollY: 50,
    onListScroll: (_call, env) =>
      env.partInView
        ? { scrollDelayTicks: 1, newScrollY: 5400, mountAfterTicks: 3 }
        : { mountAfterTicks: null },
    // Async scroll event arrives 1 tick after outer_scroll is issued.
    onOuterScroll: (_call, y) => ({ partInView: true, scrollDelayTicks: 1, newScrollY: y }),
  });
  expect(res.outerScrolls).toEqual([2100]);
  expect(res.listScrolls).toEqual([60, 60]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("user scroll during a no-list reveal is not fought with outer_scroll", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: -1,
    partTop: 2400,
    initialScrollY: 100,
    onTick: (tick, _now, env) => {
      if (tick <= 4) env.scrollY += 80;
      if (tick === 6) env.hasRef = true;
    },
  });
  expect(res.outerScrolls).toEqual([]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("card-only reveal (row null): waits grace and scrolls at most once", () => {
  const res = driveReveal({
    hasRow: false,
    initialHasRef: false,
    hasList: false,
    listIndex: -1,
    partTop: 1800,
    initialScrollY: 0,
    onOuterScroll: (_call, y) => ({ newScrollY: y, hasRef: false }),
  });
  expect(res.outerScrolls).toEqual([1800]);
  expect(res.elapsedMs).toBe(REVEAL_BUDGET_MS);
});

test("list already flinging: does not snap back while moving and highlights once row mounts", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 30,
    partTop: 1200,
    initialScrollY: 200,
    onTick: (tick, _now, env) => {
      // Simulate an active fling for the first 5 ticks.
      if (tick <= 5) env.scrollY += 150;
      if (tick === 6) env.hasRef = true;
    },
    onListScroll: () => ({ mountAfterTicks: null }),
  });
  expect(res.listScrolls).toEqual([]);
  expect(res.outerScrolls).toEqual([]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("reaching the 2s time cap stops cleanly; a row mounting right at the cap still highlights", () => {
  const timedOut = driveReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 60,
    partTop: 2100,
    initialScrollY: 50,
    onListScroll: () => ({ mountAfterTicks: null }),
    onOuterScroll: (_call, y) => ({ partInView: true, newScrollY: y }),
  });
  expect(timedOut.elapsedMs).toBe(REVEAL_BUDGET_MS);
  expect(timedOut.actions[timedOut.actions.length - 1]).toEqual({ kind: "stop", reason: "budget" });
  expect(timedOut.outerScrolls.length).toBeLessThanOrEqual(1);
  expect(timedOut.listScrolls.length).toBeLessThanOrEqual(MAX_LIST_ASKS);
  expect(timedOut.highlighted).toBe(false);

  const mountedAtCap = driveReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 60,
    partTop: 2100,
    initialScrollY: 50,
    onTick: (_tick, nowMs, env) => {
      if (nowMs >= REVEAL_BUDGET_MS) env.hasRef = true;
    },
    onListScroll: () => ({ newScrollY: 4000, mountAfterTicks: null }),
  });
  expect(mountedAtCap.elapsedMs).toBe(REVEAL_BUDGET_MS);
  expect(mountedAtCap.outerScrolls).toEqual([]);
  expect(mountedAtCap.rowScrolled).toBe(true);
  expect(mountedAtCap.highlighted).toBe(true);
});

test("unknown partTop (no card layout or ref yet): steps outer scroll one viewport per grace period until layout reports and row ends in view", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: -1,
    partTop: undefined,
    viewHeight: 600,
    initialScrollY: 0,
    onOuterScroll: (_call, y) => {
      // Scrolling down two viewports brings the far card into layout; it reports partTop = 1500
      // and mounts its row once scrolled to 1500.
      if (y >= 1500) return { newScrollY: y, partTop: 1500, hasRef: true };
      if (y >= 1200) return { newScrollY: y, partTop: 1500 };
      return { newScrollY: y };
    },
  });
  expect(res.outerScrolls).toEqual([600, 1200, 1500]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);

  // When scrolling reaches the end without the card ever reporting layout, stepping stops cleanly.
  const atEnd = driveReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: -1,
    partTop: undefined,
    viewHeight: 600,
    initialScrollY: 0,
    onOuterScroll: (_call, y) => ({ newScrollY: Math.min(y, 1200) }),
  });
  expect(atEnd.outerScrolls).toEqual([600, 1200, 1800]);
  expect(atEnd.elapsedMs).toBe(REVEAL_BUDGET_MS);
  expect(atEnd.highlighted).toBe(false);
});

test("part mounted, rows not yet: fresh row-phase budget after stepping and late list mount brings row into view", () => {
  // Stepping consumes 1700 ms before partTop resolves and the part's List mounts; the row itself
  // mounts 600 ms later (at 2300 ms total, past the initial 2000 ms) — fresh row-phase budget covers it.
  const res = driveReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: 0,
    partTop: undefined,
    viewHeight: 600,
    initialScrollY: 0,
    onTick: (_tick, nowMs, env) => {
      if (nowMs === 1700) {
        env.partTop = 1800;
        env.hasList = true;
      }
      if (nowMs === 2300) {
        env.hasRef = true;
      }
    },
    onOuterScroll: (_call, y) => ({ newScrollY: Math.min(y, 1800) }),
    onListScroll: () => ({ mountAfterTicks: null }),
  });
  expect(res.elapsedMs).toBe(2300);
  expect(res.outerScrolls.length).toBeGreaterThanOrEqual(1);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("stale partTop after layout expansion: re-aims outer_scroll within MAX_OUTER_REAIMS and reaches row", () => {
  // First outer_scroll lands at stale partTop = 1200; Part 3 expands and shifts partTop to 2400 ->
  // re-aim scrolls to 2400 and row mounts.
  const res = driveReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: 0,
    partTop: 1200,
    initialScrollY: 0,
    onOuterScroll: (call, y) => {
      if (call === 1) return { newScrollY: y, partTop: 2400 };
      return { newScrollY: y, partTop: 2400, hasRef: true };
    },
  });
  expect(res.outerScrolls).toEqual([1200, 2400]);
  expect(res.outerScrolls.length - 1).toBeLessThanOrEqual(MAX_OUTER_REAIMS);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("list no-op twice then layout shifts: re-aims outer_scroll and grants a fresh list ask to reach the row", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 2,
    partTop: 1500,
    initialScrollY: 0,
    onListScroll: (call, env) => {
      // First two list asks are no-ops before layout settles; after partTop shifts to 2600 and re-aims,
      // the third ask succeeds and mounts the row.
      if (call <= 2) return { mountAfterTicks: null };
      if ((env.partTop ?? 0) >= 2600) return { newScrollY: 2700, mountAfterTicks: 1 };
      return { mountAfterTicks: null };
    },
    onOuterScroll: (call, y) => {
      if (call === 1) return { newScrollY: y, partTop: 1500 };
      return { newScrollY: y, partTop: 2600 };
    },
    onTick: (_tick, nowMs, env) => {
      if (nowMs === 450) env.partTop = 2600;
    },
  });
  expect(res.outerScrolls).toEqual([1500, 2600]);
  expect(res.listScrolls.length).toBe(3);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("list ask, page still 3 ticks, then the list's own scroll lands -> reveal continues to the row", () => {
  // After list_scroll, a slow platform leaves scrollY unchanged for 3 ticks (>= LIST_NOOP_GRACE_TICKS)
  // before the list's own programmatic scroll lands. This must NOT be misread as a user scroll:
  // reveal waits while moving and then measures/highlights the row once it mounts.
  const res = driveReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 4,
    partTop: 1800,
    initialScrollY: 0,
    onListScroll: (call) => {
      if (call === 1) return { scrollDelayTicks: 3, newScrollY: 2200, mountAfterTicks: 4 };
      return { mountAfterTicks: null };
    },
    onOuterScroll: () => ({}),
  });
  expect(res.actions.some((a) => a.kind === "stop" && a.reason === "user_scroll")).toBe(false);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("real user-scroll input during the wait stops cleanly with user_scroll", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: 0,
    partTop: 1800,
    initialScrollY: 0,
    onOuterScroll: (_call, y) => ({ newScrollY: y }),
    onTick: (tick, _nowMs, env) => {
      // Real user-input signal (onScrollDragStart on the form's Scroll).
      if (tick === 6) {
        env.userScrolled = true;
        env.scrollY = 400;
      }
    },
  });
  expect(res.outerScrolls).toEqual([1800]);
  expect(res.actions[res.actions.length - 1]).toEqual({ kind: "stop", reason: "user_scroll" });
  expect(res.highlighted).toBe(false);
});

test("a reveal scroll matches its clamped target, not the asked offset", () => {
  expect(clampedScrollTarget(1500, 1300, 600)).toBe(700);
  const previous = { y: 100, contentHeight: 1300, viewportHeight: 600, layoutVersion: 1 };
  const next = { y: 702, contentHeight: 1300, viewportHeight: 600, layoutVersion: 1 };
  expect(classifyScrollOffsetChange(previous, next, { target: { from: 100, askedY: 1500 } })).toBe("reveal");
  expect(classifyScrollOffsetChange(previous, { ...next, y: 450 }, { target: { from: 100, askedY: 1500 } })).toBe("reveal");
  expect(classifyScrollOffsetChange(previous, { ...next, y: 900 }, { target: { from: 100, askedY: 1500 } })).toBe("user");
});

test("an offset move while content size or part layout moved is not a user scroll", () => {
  const previous = { y: 700, contentHeight: 1300, viewportHeight: 600, layoutVersion: 1 };
  const contentMoved = { y: 600, contentHeight: 1200, viewportHeight: 600, layoutVersion: 1 };
  const partMoved = { y: 650, contentHeight: 1300, viewportHeight: 600, layoutVersion: 2 };
  expect(classifyScrollOffsetChange(previous, contentMoved, undefined)).toBe("layout");
  expect(classifyScrollOffsetChange(previous, partMoved, undefined)).toBe("layout");
  expect(classifyScrollOffsetChange(previous, { ...partMoved, layoutVersion: 1 }, undefined)).toBe("user");
});

test("a list ask's own page move is not a user scroll", () => {
  const ownership = {};
  noteRevealListAsk(ownership, 100);
  const previous = { y: 100, contentHeight: 1300, viewportHeight: 600, layoutVersion: 1 };
  const moved = { y: 450, contentHeight: 1300, viewportHeight: 600, layoutVersion: 1 };
  expect(classifyScrollOffsetChange(previous, moved, ownership)).toBe("reveal");

  const timedOut = {};
  noteRevealListAsk(timedOut, 100);
  advanceRevealListAsk(timedOut, 100, false);
  advanceRevealListAsk(timedOut, 100, false);
  expect(classifyScrollOffsetChange(previous, moved, timedOut)).toBe("user");

  const rowMounted = {};
  noteRevealListAsk(rowMounted, 100);
  advanceRevealListAsk(rowMounted, 450, true);
  expect(classifyScrollOffsetChange(previous, moved, rowMounted)).toBe("user");
});

test("a wheel during a list ask still is", () => {
  const ownership = {};
  noteRevealListAsk(ownership, 100);
  noteExplicitUserScroll(ownership);
  const previous = { y: 100, contentHeight: 1300, viewportHeight: 600, layoutVersion: 1 };
  const moved = { y: 450, contentHeight: 1300, viewportHeight: 600, layoutVersion: 1 };
  expect(classifyScrollOffsetChange(previous, moved, ownership)).toBe("user");
});

test("the 6 s total cap stops a reveal even after both phase resets", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: 0,
    partTop: undefined,
    viewHeight: 600,
    initialScrollY: 0,
    onTick: (_tick, nowMs, env) => {
      if (nowMs === 2000) env.partTop = 1800;
      if (nowMs === 4000) env.hasList = true;
    },
    onOuterScroll: (_call, y) => ({ newScrollY: Math.min(y, 1800) }),
    onListScroll: () => ({ mountAfterTicks: null }),
  });
  expect(res.elapsedMs).toBe(REVEAL_MAX_TOTAL_MS);
  expect(res.actions[res.actions.length - 1]).toEqual({ kind: "stop", reason: "budget" });
  expect(res.rowScrolled).toBe(false);
  expect(res.highlighted).toBe(false);
});

test("MAX_OUTER_REAIMS allows exactly one initial and three re-aim outer scrolls before waiting out the budget", () => {
  const res = driveReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: 0,
    partTop: 1000,
    initialScrollY: 0,
    onOuterScroll: (call, y) => ({ newScrollY: y, partTop: (call + 1) * 1000 }),
  });
  expect(res.outerScrolls).toEqual([1000, 2000, 3000, 4000]);
  expect(res.outerScrolls.length).toBe(1 + MAX_OUTER_REAIMS);
  expect(res.elapsedMs).toBe(REVEAL_BUDGET_MS);
  expect(res.actions[res.actions.length - 1]).toEqual({ kind: "stop", reason: "budget" });
  expect(res.highlighted).toBe(false);
});

test("MAX_REVEAL_REARMS lets two late mounts re-arm and a third does nothing", () => {
  const stopped: StoppedReveal = { seq: 7, part: 3, row: "3:0", stoppedAtMs: 10_000, rearms: 0 };
  expect(canRearmStoppedReveal(stopped, { currentSeq: 7, nowMs: 10_100, matchPart: 3, matchRow: "3:0" })).toBe(true);
  stopped.rearms = 1;
  expect(canRearmStoppedReveal(stopped, { currentSeq: 7, nowMs: 10_200, matchRow: "3:0" })).toBe(true);
  stopped.rearms = MAX_REVEAL_REARMS;
  expect(canRearmStoppedReveal(stopped, { currentSeq: 7, nowMs: 10_300, matchPart: 3, matchRow: "3:0" })).toBe(false);
});

test("a list mount for another row in the same part does not re-arm a row reveal", () => {
  const stopped: StoppedReveal = { seq: 7, part: 3, row: "3:0", stoppedAtMs: 10_000, rearms: 0 };
  // The part's list mounts without carrying the pending row: part match alone must not re-arm.
  expect(canRearmStoppedReveal(stopped, { currentSeq: 7, nowMs: 10_100, matchPart: 3 })).toBe(false);
  // The list mounts carrying the pending row (or the row itself mounts) -> re-arms.
  expect(canRearmStoppedReveal(stopped, { currentSeq: 7, nowMs: 10_100, matchPart: 3, matchRow: "3:0" })).toBe(true);
  // A part reveal (no row) still re-arms on the part's list mount alone.
  const partStopped: StoppedReveal = { seq: 7, part: 3, row: null, stoppedAtMs: 10_000, rearms: 0 };
  expect(canRearmStoppedReveal(partStopped, { currentSeq: 7, nowMs: 10_100, matchPart: 3 })).toBe(true);
});

test("bounded re-arm: late mount 5 s after stop -> no jump; a cleared pending re-arm is not re-armed", () => {
  expect(REVEAL_REARM_WINDOW_MS).toBe(3000);
  let stopped: StoppedReveal | null = {
    seq: 7,
    part: 3,
    row: "3:0",
    stoppedAtMs: 10_000,
    rearms: 0,
  };

  // Within the 3 s re-arm window while seq is still current -> allowed.
  expect(
    canRearmStoppedReveal(stopped, { currentSeq: 7, nowMs: 10_000 + REVEAL_REARM_WINDOW_MS, matchPart: 3, matchRow: "3:0" }),
  ).toBe(true);

  // Late mount 5 s after stop (> REVEAL_REARM_WINDOW_MS) -> no jump.
  expect(canRearmStoppedReveal(stopped, { currentSeq: 7, nowMs: 15_000, matchPart: 3, matchRow: "3:0" })).toBe(false);

  // Any real user scroll clears the pending re-arm -> no jump even within the window.
  stopped = null;
  expect(canRearmStoppedReveal(stopped, { currentSeq: 7, nowMs: 10_500, matchPart: 3, matchRow: "3:0" })).toBe(false);
});

test("newer reveal seq cancels an older reveal cleanly and late ref/list re-arms only while seq is current", () => {
  // Simulate FormPage.tsx's seq check + re-arm on late ref/list registration.
  let currentSeq = 1;
  const runWithSeq = (seq: number, startMs: number, env: { hasRef: boolean; hasList: boolean; partTop: number }) => {
    const state = createRevealState(startMs, 0);
    for (let t = 1; t <= 50; t++) {
      const nowMs = startMs + t * REVEAL_TICK_MS;
      if (currentSeq !== seq) return { outcome: "superseded" as const, nowMs };
      const step = stepReveal(state, {
        nowMs,
        scrollY: 0,
        hasRow: true,
        hasRef: env.hasRef,
        hasList: env.hasList,
        listIndex: env.hasList ? 0 : -1,
        partTop: env.partTop,
      });
      if (step.kind === "measure") return { outcome: "highlighted" as const, nowMs };
      if (step.kind === "stop") return { outcome: step.reason ?? "budget", nowMs };
    }
    return { outcome: "budget" as const, nowMs: startMs + REVEAL_BUDGET_MS };
  };

  // 1) Budget expires while rows have not mounted yet -> stops with "budget", then ref mounts while seq=1 is
  // still current -> re-arms and immediately highlights (no press ends with nothing done).
  const env = { hasRef: false, hasList: false, partTop: 1500 };
  const first = runWithSeq(1, 0, env);
  expect(first.outcome).toBe("budget");
  env.hasList = true;
  env.hasRef = true;
  const rearmed = runWithSeq(1, first.nowMs, env);
  expect(rearmed.outcome).toBe("highlighted");

  // 2) If a newer reveal (seq=2) superseded seq=1, seq=1 stops cleanly as superseded and never highlights.
  currentSeq = 2;
  const superseded = runWithSeq(1, 0, { hasRef: false, hasList: false, partTop: 1500 });
  expect(superseded.outcome).toBe("superseded");
});
