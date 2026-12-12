import { expect, test } from "nsh/test";
import { nextRevealStep, REVEAL_MAX_TRIES, type RevealLastAction, type RevealStepAction } from "./revealPlan";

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
  onListScroll?: (callNum: number, partInView: boolean) => boolean;
  onOuterScroll?: (callNum: number) => { partInView: boolean; hasRef: boolean; hasList?: boolean };
}): SimResult {
  let hasRef = opts.initialHasRef;
  let hasList = opts.hasList;
  let partInView = opts.initialHasRef;
  let lastAction: RevealLastAction = "none";
  const actions: RevealStepAction[] = [];
  const listScrolls: number[] = [];
  const outerScrolls: number[] = [];
  let rowScrolled = false;
  let highlighted = false;
  let ticks = 0;

  for (let tries = 0; tries < REVEAL_MAX_TRIES; tries++) {
    ticks += 1;
    const step = nextRevealStep({
      hasRow: true,
      hasRef,
      hasList,
      listIndex: hasList ? opts.listIndex : -1,
      lastAction,
      partTop: opts.partTop,
    });
    actions.push(step);
    if (step.kind === "list_scroll") {
      listScrolls.push(step.index);
      lastAction = "list_scroll";
      if (opts.onListScroll?.(listScrolls.length, partInView)) hasRef = true;
      continue;
    }
    if (step.kind === "outer_scroll") {
      outerScrolls.push(step.y);
      lastAction = "outer_scroll";
      const out = opts.onOuterScroll?.(outerScrolls.length);
      if (out) {
        partInView = out.partInView;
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

test("folded part with unmaterialized list where first scrollToIndex does not move outer scroll still brings row into view and highlights it", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 1,
    partTop: 2100,
    onListScroll: () => false,
    onOuterScroll: () => ({ partInView: true, hasRef: true }),
  });
  expect(res.listScrolls).toEqual([1]);
  expect(res.outerScrolls).toEqual([2100]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
  expect(res.ticks).toBe(3);
});

test("folded part with long list and deep target row (index 60): outer scroll brings part into view, then second list scroll reaches row 60 and highlights it", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 60,
    partTop: 2100,
    // First scrollToIndex fails while part is offscreen; once outer_scroll brings part into view,
    // only rows 0..10 materialize, so the second scrollToIndex(60) brings row 60 into view.
    onListScroll: (_call, partInView) => partInView,
    onOuterScroll: () => ({ partInView: true, hasRef: false }),
  });
  expect(res.actions.map((a) => a.kind)).toEqual(["list_scroll", "outer_scroll", "list_scroll", "measure"]);
  expect(res.listScrolls).toEqual([60, 60]);
  expect(res.outerScrolls).toEqual([2100]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
  expect(res.ticks).toBe(4);
});

test("folded part far below with no list yet: outer scroll brings part and list, then list scroll reaches deep row and highlights it", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: 60,
    partTop: 2400,
    onListScroll: (_call, partInView) => partInView,
    onOuterScroll: () => ({ partInView: true, hasRef: false, hasList: true }),
  });
  expect(res.actions.map((a) => a.kind)).toEqual(["outer_scroll", "list_scroll", "measure"]);
  expect(res.outerScrolls).toEqual([2400]);
  expect(res.listScrolls).toEqual([60]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
});

test("never exceeds the tick limit and never issues two outer scrolls in a row without a list ask between when a list exists", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 60,
    partTop: 2100,
    onListScroll: () => false,
    onOuterScroll: () => ({ partInView: true, hasRef: false }),
  });
  expect(res.ticks).toBe(REVEAL_MAX_TRIES);
  expect(res.rowScrolled).toBe(false);
  expect(res.highlighted).toBe(false);
  for (let i = 1; i < res.actions.length; i++) {
    expect(res.actions[i - 1].kind === "outer_scroll" && res.actions[i].kind === "outer_scroll").toBe(false);
  }
  expect(res.listScrolls.length).toBe(REVEAL_MAX_TRIES / 2);
  expect(res.outerScrolls.length).toBe(REVEAL_MAX_TRIES / 2);
});
