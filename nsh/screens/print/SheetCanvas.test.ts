// computeHit's grouping: what the hover overlay draws for a mapped cell (union, multi, single),
// and nothing for a cell with no counterpart on the form page. A fake bridge stands in for the
// form page; the sheet is two form pages' worth of cells on one sheet. And canvasFamily: the face
// a canvas is given for the sheet's own, per system.
import { expect, test } from "nsh/test";
import { canvasFamily, computeHit, layoutWordSpacedRuns } from "./SheetCanvas";
import { canvasFamily, computeHit, layoutFieldLines } from "./SheetCanvas";
import { registerFormBridge, type PreviewTarget } from "./focusBridge";
import type { SheetPaper, SheetText } from "./native";

// The cells' form-page positions (the page's affine is identity, the sheet is its own size).
function sheet(): SheetPaper {
  const cell = (id: string, writerKey: string, x: number, y: number, w: number, h: number) => ({ id, writerKey, x, y, w, h });
  return {
    label: "Page 1 of 1",
    flow: false,
    width: 600,
    height: 800,
    pages: [
      {
        transform: [1, 0, 0, 1, 0, 0],
        rules: [],
        texts: [],
        fields: [],
        cells: [
          // A TIN's four digit groups (multi).
          cell("p1c20", "tin1", 100, 100, 40, 18),
          cell("p1c22", "tin2", 160, 100, 40, 18),
          cell("p1c24", "tin3", 220, 100, 40, 18),
          cell("p1c26", "tinB", 280, 100, 60, 18),
          // Calendar vs Fiscal (single each).
          cell("p1c7", "cal", 100, 140, 13, 11),
          cell("p1c8", "fisc", 160, 140, 13, 11),
          // A money join's peso and cents (union).
          cell("p1c55", "amt", 100, 200, 170, 18),
          cell("p1c57", "amt", 300, 200, 28, 18),
          // A schedule row's cells (union).
          cell("p2c14", "atc1", 40, 300, 70, 18),
          cell("p2c15", "amt1", 120, 300, 170, 18),
          cell("p2c18", "rate1", 300, 300, 28, 18),
          // A Rule 6 specify cell and its continuation band: SAME cell id on both.
          cell("p1c187", "specify", 100, 500, 151, 10),
          cell("p1c187", "specify", 100, 514, 200, 10),
          // Never mapped: the BIR-use-only box.
          cell("p1c0", "", 100, 400, 200, 18),
        ],
      },
    ],
  };
}

const SCALE_SIZE = { width: 600, height: 800 }; // scale 1: display units are the cells' own points

function fakeBridge(): () => void {
  const targets: Record<string, PreviewTarget> = {
    tin1: { groupId: "tin:0:1", mode: "multi", rowId: "0:1" },
    tin2: { groupId: "tin:0:1", mode: "multi", rowId: "0:1" },
    tin3: { groupId: "tin:0:1", mode: "multi", rowId: "0:1" },
    tinB: { groupId: "tin:0:1", mode: "multi", rowId: "0:1" },
    cal: { groupId: "cell:p1c7", mode: "single", rowId: "0:0" },
    fisc: { groupId: "cell:p1c8", mode: "single", rowId: "0:0" },
    amt: { groupId: "money:amt", mode: "union", rowId: "1:2" },
    atc1: { groupId: "sched:2:0:0", mode: "union", rowId: "2:0", scheduleRow: 0 },
    amt1: { groupId: "sched:2:0:0", mode: "union", rowId: "2:0", scheduleRow: 0 },
    rate1: { groupId: "sched:2:0:0", mode: "union", rowId: "2:0", scheduleRow: 0 },
    specify: { groupId: "key:specify", mode: "multi", rowId: "3:4" },
  };
  return registerFormBridge({
    formCode: "TEST",
    resolveCell: (_cellId, writerKey) => targets[writerKey] ?? null,
    focusTarget: () => true,
  });
}

test("the TIN's digit groups light up together (multi, one box per group)", () => {
  const leave = fakeBridge();
  try {
    const hit = computeHit({ x: 110, y: 105 }, sheet(), SCALE_SIZE, "TEST");
    expect(hit).not.toBe(null);
    expect(hit!.target.mode).toBe("multi");
    expect(hit!.rects.length).toBe(4);
    expect(hit!.rects[0]).toEqual({ key: "p1c20-0", x: 100, y: 100, w: 40, h: 18 });
    expect(hit!.rects[3].key).toBe("p1c26-3");
  } finally {
    leave();
  }
});

test("Calendar and Fiscal box individually (single), resolving to the same row", () => {
  const leave = fakeBridge();
  try {
    const cal = computeHit({ x: 105, y: 145 }, sheet(), SCALE_SIZE, "TEST");
    expect(cal!.target.mode).toBe("single");
    expect(cal!.rects.length).toBe(1);
    expect(cal!.rects[0].key).toBe("p1c7");
    const fisc = computeHit({ x: 165, y: 145 }, sheet(), SCALE_SIZE, "TEST");
    expect(fisc!.rects.length).toBe(1);
    expect(fisc!.rects[0].key).toBe("p1c8");
    expect(cal!.target.rowId).toBe(fisc!.target.rowId);
  } finally {
    leave();
  }
});

test("a money join's peso and cent cells share one bounding box (union)", () => {
  const leave = fakeBridge();
  try {
    const hit = computeHit({ x: 310, y: 205 }, sheet(), SCALE_SIZE, "TEST");
    expect(hit!.target.mode).toBe("union");
    expect(hit!.rects.length).toBe(1);
    expect(hit!.rects[0]).toEqual({ key: "money:amt-union", x: 100, y: 200, w: 228, h: 18 });
  } finally {
    leave();
  }
});

test("a schedule row is one union box over its cells", () => {
  const leave = fakeBridge();
  try {
    const hit = computeHit({ x: 130, y: 305 }, sheet(), SCALE_SIZE, "TEST");
    expect(hit!.target.mode).toBe("union");
    expect(hit!.target.scheduleRow).toBe(0);
    expect(hit!.rects.length).toBe(1);
    expect(hit!.rects[0].x).toBe(40);
    expect(hit!.rects[0].w).toBe(288);
  } finally {
    leave();
  }
});

test("an unmapped cell (no form counterpart) and a missing bridge give nothing", () => {
  const leave = fakeBridge();
  try {
    expect(computeHit({ x: 110, y: 405 }, sheet(), SCALE_SIZE, "TEST")).toBe(null);
    expect(computeHit({ x: 110, y: 105 }, sheet(), SCALE_SIZE, "OTHER")).toBe(null);
  } finally {
    leave();
  }
  expect(computeHit({ x: 110, y: 105 }, sheet(), SCALE_SIZE, "TEST")).toBe(null);
});

test("a Rule 6 cell and its continuation band share the cell id: the boxes' keys are still unique", () => {
  const leave = fakeBridge();
  try {
    const hit = computeHit({ x: 110, y: 505 }, sheet(), SCALE_SIZE, "TEST");
    expect(hit).not.toBe(null);
    expect(hit!.target.mode).toBe("multi");
    expect(hit!.rects.length).toBe(2);
    const keys = hit!.rects.map((r) => r.key);
    expect(new Set(keys).size).toBe(2);
    expect(keys).toEqual(["p1c187-0", "p1c187-1"]);
  } finally {
    leave();
  }
});

test("a canvas is given the sheet's own faces, and on Windows the installed faces they are metric-compatible with", () => {
  // Registered with the app, and found by the canvas, on these.
  for (const os of ["macos", "linux", "ios", "android"]) {
    expect(canvasFamily("Arimo", os)).toBe("Arimo");
    expect(canvasFamily("Tinos", os)).toBe("Tinos");
  }
  // The Windows canvas reads the system's fonts only: the faces Arimo and Tinos were drawn to match.
  expect(canvasFamily("Arimo", "windows")).toBe("Arial");
  expect(canvasFamily("Tinos", "windows")).toBe("Times New Roman");
  // Any other family is named as it is.
  expect(canvasFamily("Consolas", "windows")).toBe("Consolas");
});

test("layoutWordSpacedRuns skips sub-pixel PDF word-spacing noise and avoids ceil drift when splitting", () => {
  const ceilMeasure = (s: string) => Math.ceil(s.length * 4.3);
  // Sub-pixel word-spacing (e.g. 0.0177pt on " Total Tax Credits/Payments ", 0.1005pt on long lines) stays a single run.
  expect(layoutWordSpacedRuns(" Total Tax Credits/Payments ", 0.0177, 0, ceilMeasure)).toBe(null);
  expect(layoutWordSpacedRuns(" Seller's Name ", 0.0167, 0, ceilMeasure)).toBe(null);
  expect(layoutWordSpacedRuns("a b c d e f g h i j k l", 0.1005, 0, ceilMeasure)).toBe(null);
  // Real word-spacing (e.g. 7.7298pt on "0 0") splits with prefix measurement so ceil rounding never accumulates.
  const runs = layoutWordSpacedRuns("0 0", 7.7298, 0.0575, (s) => s.length * 4);
  expect(runs).not.toBe(null);
  expect(runs!.length).toBe(2);
  expect(runs![0]).toEqual({ word: "0", xOffset: 0 });
  expect(runs![1].word).toBe("0");
  expect(Math.abs(runs![1].xOffset - (8 + 2 * 0.0575 + 7.7298))).toBeLessThan(1e-6);
});

test("layoutFieldLines keeps a single-line field unchanged at midY", () => {
  const measure = (s: string) => s.length * 5;
  const lines = layoutFieldLines("JUANA SANTOS", 100, 19, 109.5, 200, 9.36, false, measure);
  expect(lines).toEqual([{ text: "JUANA SANTOS", y: 109.5 }]);
});

test("layoutFieldLines splits explicit line breaks with CSS line-height centered on midY", () => {
  const measure = (s: string) => s.length * 5;
  const lines = layoutFieldLines("SPECIAL ECONOMIC ZONE\nENTERPRISE", 188.88, 18.96, 198.36, 166.56, 9.36, false, measure);
  expect(lines.length).toBe(2);
  expect(lines[0].text).toBe("SPECIAL ECONOMIC ZONE");
  expect(lines[1].text).toBe("ENTERPRISE");
  expect(Math.abs(lines[0].y - (198.36 - 4.68))).toBeLessThan(1e-6);
  expect(Math.abs(lines[1].y - (198.36 + 4.68))).toBeLessThan(1e-6);
  // No line passed to fillText ever contains a line-break character.
  for (const l of lines) expect(l.text.includes("\n")).toBe(false);
});

test("layoutFieldLines wraps by measured width when CSS white-space wraps", () => {
  const measure = (s: string) => s.length * 5;
  const lines = layoutFieldLines("SPECIAL ECONOMIC ZONE ENTERPRISE", 100, 24, 112, 110, 10, true, measure);
  expect(lines.map((l) => l.text)).toEqual(["SPECIAL ECONOMIC ZONE", "ENTERPRISE"]);
  expect(Math.abs(lines[0].y - 107)).toBeLessThan(1e-6);
  expect(Math.abs(lines[1].y - 117)).toBeLessThan(1e-6);
});

test("layoutFieldLines drops lines completely outside the clipped box when a value overflows", () => {
  const measure = (s: string) => s.length * 5;
  // 5 lines of 10pt (= 50pt) centered inside a 19pt box [100, 119] (midY = 109.5):
  // centers at 89.5, 99.5, 109.5, 119.5, 129.5.
  // Line 0 [84.5..94.5] is completely above 100; Line 4 [124.5..134.5] is completely below 119.
  const wrapped = layoutFieldLines("ALPHA BRAVO CHARLIE DELTA ECHO", 100, 19, 109.5, 40, 10, true, measure);
  expect(wrapped.map((l) => l.text)).toEqual(["BRAVO", "CHARLIE", "DELTA"]);
  // And under white-space: pre (wrap=false), an overflowing single line stays one line (clipped horizontally by the box).
  const pre = layoutFieldLines("VERY LONG UNBROKEN LINE THAT EXCEEDS BOX WIDTH", 100, 19, 109.5, 40, 10, false, measure);
  expect(pre).toEqual([{ text: "VERY LONG UNBROKEN LINE THAT EXCEEDS BOX WIDTH", y: 109.5 }]);
});

test("layoutFieldLines binary-searches wrap breaks so a 200-char line uses under 40 measure calls", () => {
  // Type-level check pinning SheetText's generated camelCase fields from Rust's SheetText (line_height, wrap).
  const textProps: Pick<SheetText, "lineHeight" | "wrap"> = { lineHeight: 9.36, wrap: true };
  expect(textProps.lineHeight).toBe(9.36);
  expect(textProps.wrap).toBe(true);

  // 200-character line of 9-char words + spaces (20 words = 199 chars + "X" = 200 chars).
  const line = `${Array.from({ length: 20 }, (_, i) => `WORD${String(i).padStart(5, "0")}`).join(" ")}X`;
  expect(line.length).toBe(200);
  let calls = 0;
  const measure = (s: string) => {
    calls += 1;
    return s.length * 5;
  };
  const lines = layoutFieldLines(line, 0, 200, 100, 300, 10, true, measure);
  expect(lines.length).toBe(4);
  for (const l of lines) expect(l.text.length * 5).toBeLessThanOrEqual(300);
  expect(lines.map((l) => l.text).join(" ")).toBe(line);
  expect(calls).toBeLessThan(40);
});
