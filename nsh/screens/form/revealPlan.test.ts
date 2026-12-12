import { expect, test } from "nsh/test";
import {
  LIST_NOOP_GRACE_TICKS,
  nextRevealStep,
  REVEAL_MAX_TRIES,
  type RevealLastAction,
  type RevealStepAction,
} from "./revealPlan";

interface SimResult {
  ticks: number;
  actions: RevealStepAction[];
  listScrolls: number[];
  outerScrolls: number[];
  rowScrolled: boolean;
  highlighted: boolean;
}

function runSimulatedReveal(opts: {
  initialHasRef: boolean;
  hasList: boolean;
  listIndex: number;
  partTop: number | undefined;
  initialScrollY?: number;
  /** Called when list_scroll runs; returns new outer scrollY and after how many ticks the row mounts (null = never). */
  onListScroll?: (
    callNum: number,
    partInView: boolean,
    scrollY: number,
  ) => { newScrollY: number; mountAfterTicks: number | null };
  /** Called when outer_scroll runs. */
  onOuterScroll?: (
    callNum: number,
    y: number,
  ) => { partInView: boolean; hasRef: boolean; hasList?: boolean; newScrollY: number };
}): SimResult {
  let hasRef = opts.initialHasRef;
  let hasList = opts.hasList;
  let partInView = opts.initialHasRef;
  let scrollY = opts.initialScrollY ?? 0;
  let askScrollY = scrollY;
  let ticksSinceAsk = 0;
  let pendingMountIn: number | null = null;
  let lastAction: RevealLastAction = "none";
  const actions: RevealStepAction[] = [];
  const listScrolls: number[] = [];
  const outerScrolls: number[] = [];
  let rowScrolled = false;
  let highlighted = false;
  let ticks = 0;

  for (let tries = 0; tries < REVEAL_MAX_TRIES; tries++) {
    ticks += 1;
    if (lastAction === "list_scroll") ticksSinceAsk += 1;
    if (pendingMountIn !== null) {
      pendingMountIn -= 1;
      if (pendingMountIn <= 0) {
        hasRef = true;
        pendingMountIn = null;
      }
    }
    const step = nextRevealStep({
      hasRow: true,
      hasRef,
      hasList,
      listIndex: hasList ? opts.listIndex : -1,
      lastAction,
      partTop: opts.partTop,
      movedSinceAsk: Math.abs(scrollY - askScrollY) > 0.5,
      ticksSinceAsk,
    });
    actions.push(step);
    if (step.kind === "list_scroll") {
      askScrollY = scrollY;
      ticksSinceAsk = 0;
      listScrolls.push(step.index);
      lastAction = "list_scroll";
      const out = opts.onListScroll?.(listScrolls.length, partInView, scrollY);
      if (out) {
        scrollY = out.newScrollY;
        pendingMountIn = out.mountAfterTicks;
      }
      continue;
    }
    if (step.kind === "outer_scroll") {
      outerScrolls.push(step.y);
      lastAction = "outer_scroll";
      ticksSinceAsk = 0;
      pendingMountIn = null;
      const out = opts.onOuterScroll?.(outerScrolls.length, step.y);
      if (out) {
        partInView = out.partInView;
        scrollY = out.newScrollY;
        if (out.hasRef) hasRef = true;
        if (out.hasList !== undefined) hasList = out.hasList;
      }
      continue;
    }
    if (step.kind === "measure") {
      rowScrolled = true;
      highlighted = true;
      break;
    }
  }
  return { ticks, actions, listScrolls, outerScrolls, rowScrolled, highlighted };
}

test("target already in view: measures immediately with no outer scroll or list scroll", () => {
  const res = runSimulatedReveal({
    initialHasRef: true,
    hasList: true,
    listIndex: 1,
    partTop: 1850,
  });
  expect(res.ticks).toBe(1);
  expect(res.listScrolls).toEqual([]);
  expect(res.outerScrolls).toEqual([]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("list ask moves the page and row mounts on the 3rd tick after: zero outer scrolls issued", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 45,
    partTop: 1200,
    initialScrollY: 100,
    onListScroll: () => ({ newScrollY: 3200, mountAfterTicks: 3 }),
  });
  expect(res.listScrolls).toEqual([45]);
  expect(res.outerScrolls).toEqual([]);
  expect(res.actions.map((a) => a.kind)).toEqual(["list_scroll", "wait", "wait", "measure"]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("folded part where first list ask is a no-op: waits grace, outer scrolls to part top, then brings row into view and highlights it", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 1,
    partTop: 2100,
    initialScrollY: 50,
    onListScroll: (call, partInView, y) =>
      partInView ? { newScrollY: 2150, mountAfterTicks: 1 } : { newScrollY: y, mountAfterTicks: null },
    onOuterScroll: (_call, y) => ({ partInView: true, hasRef: false, newScrollY: y }),
  });
  // Tick 0: list_scroll (no-op); Tick 1: wait (grace 1); Tick 2: outer_scroll (grace=2 elapsed);
  // Tick 3: list_scroll (succeeds); Tick 4: measure.
  expect(LIST_NOOP_GRACE_TICKS).toBe(2);
  expect(res.actions.map((a) => a.kind)).toEqual(["list_scroll", "wait", "outer_scroll", "list_scroll", "measure"]);
  expect(res.outerScrolls).toEqual([2100]);
  expect(res.listScrolls).toEqual([1, 1]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("deep row index 60: first ask no-op, second ask after outer scroll moves page and row mounts 2 ticks later: exactly one outer scroll", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 60,
    partTop: 2100,
    initialScrollY: 50,
    onListScroll: (_call, partInView, y) =>
      partInView ? { newScrollY: 5400, mountAfterTicks: 2 } : { newScrollY: y, mountAfterTicks: null },
    onOuterScroll: (_call, y) => ({ partInView: true, hasRef: false, newScrollY: y }),
  });
  expect(res.actions.map((a) => a.kind)).toEqual([
    "list_scroll",
    "wait",
    "outer_scroll",
    "list_scroll",
    "wait",
    "measure",
  ]);
  expect(res.outerScrolls).toEqual([2100]);
  expect(res.listScrolls).toEqual([60, 60]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("folded part far below with no list yet: outer scroll brings part and list, then list scroll reaches deep row and highlights it", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: 60,
    partTop: 2400,
    initialScrollY: 0,
    onListScroll: (_call, partInView, y) =>
      partInView ? { newScrollY: 5600, mountAfterTicks: 2 } : { newScrollY: y, mountAfterTicks: null },
    onOuterScroll: (_call, y) => ({ partInView: true, hasRef: false, hasList: true, newScrollY: y }),
  });
  expect(res.actions.map((a) => a.kind)).toEqual(["outer_scroll", "list_scroll", "wait", "measure"]);
  expect(res.outerScrolls).toEqual([2400]);
  expect(res.listScrolls).toEqual([60]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("tick limit is respected and never issues two outer scrolls in a row without a list ask between when a list exists", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 60,
    partTop: 2100,
    initialScrollY: 50,
    onListScroll: (_call, _inView, y) => ({ newScrollY: y, mountAfterTicks: null }),
    onOuterScroll: (_call, y) => ({ partInView: true, hasRef: false, newScrollY: y }),
  });
  expect(res.ticks).toBe(REVEAL_MAX_TRIES);
  expect(res.rowScrolled).toBe(false);
  expect(res.highlighted).toBe(false);
  const nonWait = res.actions.filter((a) => a.kind !== "wait");
  for (let i = 1; i < nonWait.length; i++) {
    expect(nonWait[i - 1].kind === "outer_scroll" && nonWait[i].kind === "outer_scroll").toBe(false);
  }
});
