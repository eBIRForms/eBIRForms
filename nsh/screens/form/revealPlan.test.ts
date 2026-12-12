import { expect, test } from "nsh/test";
import { nextRevealStep, REVEAL_MAX_TRIES } from "./revealPlan";

interface SimResult {
  ticks: number;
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
  listScrollMaterializes: boolean;
  outerScrollMaterializes: boolean;
}): SimResult {
  let hasRef = opts.initialHasRef;
  let askedList = false;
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
      hasList: opts.hasList,
      listIndex: opts.listIndex,
      askedList,
      partTop: opts.partTop,
    });
    if (step.kind === "list_scroll") {
      listScrolls.push(step.index);
      askedList = true;
      if (opts.listScrollMaterializes) hasRef = true;
      continue;
    }
    if (step.kind === "outer_scroll") {
      outerScrolls.push(step.y);
      if (opts.outerScrollMaterializes) hasRef = true;
      continue;
    }
    if (step.kind === "measure") {
      rowScrolled = true;
      highlighted = true;
      break;
    }
  }
  return { ticks, listScrolls, outerScrolls, rowScrolled, highlighted };
}

test("target already in view: measures immediately with no outer scroll or list scroll", () => {
  const res = runSimulatedReveal({
    initialHasRef: true,
    hasList: true,
    listIndex: 1,
    partTop: 1850,
    listScrollMaterializes: true,
    outerScrollMaterializes: true,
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
    listScrollMaterializes: false,
    outerScrollMaterializes: true,
  });
  expect(res.listScrolls).toEqual([1]);
  expect(res.outerScrolls).toEqual([2100]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
  expect(res.ticks).toBe(3);
});

test("folded part far below with no list yet: outer scroll first, then row scroll and highlight", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: false,
    listIndex: -1,
    partTop: 2400,
    listScrollMaterializes: false,
    outerScrollMaterializes: true,
  });
  expect(res.listScrolls).toEqual([]);
  expect(res.outerScrolls).toEqual([2400]);
  expect(res.rowScrolled).toBe(true);
  expect(res.highlighted).toBe(true);
  expect(res.ticks).toBe(2);
});

test("never exceeds the existing tick limit when a row never materializes", () => {
  const res = runSimulatedReveal({
    initialHasRef: false,
    hasList: true,
    listIndex: 1,
    partTop: 2100,
    listScrollMaterializes: false,
    outerScrollMaterializes: false,
  });
  expect(res.ticks).toBe(REVEAL_MAX_TRIES);
  expect(res.listScrolls).toEqual([1]);
  expect(res.outerScrolls.length).toBe(REVEAL_MAX_TRIES - 1);
  expect(res.rowScrolled).toBe(false);
  expect(res.highlighted).toBe(false);
});
