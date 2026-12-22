// computeHit's grouping: what the hover overlay draws for a mapped cell (union, multi, single),
// and nothing for a cell with no counterpart on the form page. A fake bridge stands in for the
// form page; the sheet is two form pages' worth of cells on one sheet. A click makes a box the preview's one current
// box of its preview, across pages, in place of the form's own outline: the focus the click's reveal causes keeps it (a
// locked box's row hands its first open box the focus), any other focus ends it for good. And canvasFamily: the face
// a canvas is given for the sheet's own, per system.
import { effect, signal } from "nsh";
import { expect, test } from "nsh/test";
import { canvasFamily, clipCorners, computeHit, currentPreviewBox, drawPage, focusFromPress, formGuideShown, guidedRects, isInk, layoutFieldLines, pageEdges, pressedElsewhere, pressPreviewBox, releasePreviewBox, sheetOpsProblem, snapRect, snapSpan, spacedTextWidth, windowPixelRatio, windowScale, wrapLineByWidth } from "./SheetCanvas";
import { sheetGlyphAdvance } from "./sheet-font-metrics";
import { registerFormBridge, type GuideFocus, type PreviewTarget } from "./focusBridge";
import type { SheetOp, SheetOpsPage } from "./native";

// The cells' form-page positions (the page's affine is identity, the sheet is its own size).
function sheet(): SheetOpsPage {
  const cell = (id: string, writerKey: string, x: number, y: number, w: number, h: number) => ({ id, writerKey, x, y, w, h });
  return {
    label: "Page 1 of 1",
    width: 600,
    height: 800,
    ops: [],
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

test("a schedule row printed in two places gets one box in each, never one over the row printed between them", () => {
  // 1700's Schedule 1: each row's name over its TIN up top, its amount in the continuation part below the other rows.
  const cell = (id: string, writerKey: string, x: number, y: number, w: number, h: number) => ({ id, writerKey, x, y, w, h });
  const page: SheetOpsPage = {
    label: "Page 2 of 2",
    width: 600,
    height: 800,
    ops: [],
    cells: [
      cell("p2c1", "name1", 80, 100, 500, 18),
      cell("p2c2", "tin1", 380, 118, 200, 18),
      cell("p2c3", "name2", 80, 136, 500, 18),
      cell("p2c4", "tin2", 380, 154, 200, 18),
      cell("p2c5", "amt1", 250, 200, 120, 18),
      cell("p2c6", "amt2", 250, 218, 120, 18),
    ],
  };
  const row = (index: number): PreviewTarget => ({ groupId: `sched:5:0:${index}`, mode: "union", rowId: "5:0", scheduleRow: index });
  const targets: Record<string, PreviewTarget> = { name1: row(0), tin1: row(0), amt1: row(0), name2: row(1), tin2: row(1), amt2: row(1) };
  const leave = registerFormBridge({ formCode: "TWO", resolveCell: (_cellId, writerKey) => targets[writerKey] ?? null, focusTarget: () => true });
  try {
    const first = computeHit({ x: 100, y: 105 }, page, SCALE_SIZE, "TWO");
    expect(first!.rects).toEqual([
      { key: "sched:5:0:0-union", x: 80, y: 100, w: 500, h: 36 },
      { key: "sched:5:0:0-union-1", x: 250, y: 200, w: 120, h: 18 },
    ]);
    // The amount leads to the same row and lights the same two boxes.
    expect(computeHit({ x: 300, y: 205 }, page, SCALE_SIZE, "TWO")!.rects).toEqual(first!.rects);
    // Row 2: one rectangle round its name and its amount would cover row 1's amount, so two boxes as well.
    expect(computeHit({ x: 100, y: 140 }, page, SCALE_SIZE, "TWO")!.rects.length).toBe(2);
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

/**
 * The click tests' form rows: the amount ("amt", computed, locked) shares its row with an open box ("atc1"); "0:4" is a
 * schedule table whose row N ("amt1") is not added yet, so a click on it leads to Add row, and row M ("rate1") is.
 */
const GUIDE_ROWS: Record<string, string> = { tin1: "0:1", tin2: "0:1", tin3: "0:1", tinB: "0:1", cal: "0:2", fisc: "0:2", amt: "0:3", atc1: "0:3", amt1: "0:4", rate1: "0:4" };
const GUIDE_LOCKED = new Set(["amt"]);

/**
 * A form page for the click tests: a box it can focus takes the page's focus, and Form guide follows the focus. A click
 * on the locked amount reveals its row, and the row's first open box takes the focus (the page's focusRow). A click on
 * schedule row N reveals its table and puts the keyboard on Add row, no field. The specify box has a note: no field
 * shows it, and a click on it leaves the form as it is. `focusAtOnce` false: the reveal's focus comes later, when the
 * test calls focusInForm(key, true), or never (a reveal the filer stopped by scrolling). focusInForm(key) alone is the
 * filer's own focus. pickAgain(key) is a press on the field that has the keyboard already: as in the app it is no new
 * focus, and the page reports the field once more only after a click on the preview that led to another field, or to
 * none (FormSession.picked).
 */
function guideBridge(focusAtOnce = true): { leave: () => void; focusInForm: (key: string, reveal?: boolean) => void; pickAgain: (key: string) => void; focus: () => GuideFocus | null } {
  const focus = signal<GuideFocus | null>(null);
  let seq = 0;
  let previewLeads = false;
  let clicked: string | null = null;
  const focusInForm = (key: string, reveal = false) => {
    if (!reveal) previewLeads = false;
    focus.set({ key, seq: ++seq, row: GUIDE_ROWS[key], ...(reveal ? { reveal } : {}) });
  };
  const pickAgain = (key: string) => {
    if (focus()?.key !== key) throw new Error(`${key} has no keyboard to keep: focusInForm`);
    if (previewLeads && clicked !== key) focusInForm(key);
  };
  const target = (writerKey: string): PreviewTarget =>
    writerKey === "specify"
      ? { groupId: "key:specify", mode: "union", rowId: "", note: "No field on the form shows this box." }
      : writerKey === "amt1"
        ? { groupId: "key:amt1", mode: "union", rowId: "0:4", focusKey: "add-row:0:4" }
        : { groupId: `key:${writerKey}`, mode: "union", rowId: GUIDE_ROWS[writerKey], focusKey: writerKey };
  const firstOpen = (row: string) => Object.keys(GUIDE_ROWS).find((key) => GUIDE_ROWS[key] === row && !GUIDE_LOCKED.has(key))!;
  const leave = registerFormBridge({
    formCode: "GUIDE",
    resolveCell: (_cellId, writerKey) => target(writerKey),
    focusTarget: (t) => {
      if (t.note !== undefined) return false;
      clicked = t.focusKey!;
      if (focusAtOnce && !t.focusKey!.startsWith("add-row:")) focusInForm(GUIDE_LOCKED.has(t.focusKey!) ? firstOpen(t.rowId) : t.focusKey!, true);
      return true;
    },
    previewClicked: () => {
      previewLeads = true;
      clicked = null;
    },
    guideFocus: () => focus(),
    guideCell: (_cellId, writerKey) => focus()?.key === writerKey,
  });
  return { leave, focusInForm, pickAgain, focus: () => focus() };
}

/** What a page of the preview outlines: the current box (by its group) and the boxes of the field the form focused. */
function outlined(page: SheetOpsPage, owner: object): string[] {
  const current = currentPreviewBox("GUIDE", owner);
  const guided = formGuideShown("GUIDE") ? guidedRects(page, SCALE_SIZE, "GUIDE").map((r) => r.key) : [];
  return [...(current ? [`current ${current.groupId}`] : []), ...guided];
}

/** A click on a page of the preview `previewKey` at `pos`, as SheetCanvas makes it. */
function click(page: SheetOpsPage, owner: object, pos: { x: number; y: number }, previewKey = "GUIDE") {
  pressPreviewBox(previewKey, owner, computeHit(pos, page, SCALE_SIZE, previewKey));
}

const TIN1 = { x: 110, y: 105 };
const AMOUNT = { x: 310, y: 205 };
const FISCAL = { x: 165, y: 145 };
const PAPER = { x: 500, y: 700 };
const SPECIFY = { x: 110, y: 505 };
const SCHEDULE_ROW_N = { x: 130, y: 305 };

test("a click on a locked box after another box outlines the locked box alone", () => {
  const { leave } = guideBridge();
  const page = sheet();
  const owner = {};
  try {
    click(page, owner, TIN1);
    expect(outlined(page, owner)).toEqual(["current key:tin1"]);
    // The amount can't take the form's focus; its row's open box does, and the amount stays the box outlined.
    click(page, owner, AMOUNT);
    expect(outlined(page, owner)).toEqual(["current key:amt"]);
  } finally {
    releasePreviewBox(owner);
    leave();
  }
});

test("a click on page 2 leaves no outline on page 1: the preview has one current box", () => {
  const { leave } = guideBridge();
  const [first, second] = [sheet(), sheet()];
  const [one, two] = [{}, {}];
  try {
    click(first, one, TIN1);
    expect(outlined(first, one)).toEqual(["current key:tin1"]);
    click(second, two, FISCAL);
    expect(outlined(first, one)).toEqual([]);
    expect(outlined(second, two)).toEqual(["current key:fisc"]);
    // Page 1 drops its hover fill too; page 2 keeps its own.
    expect(pressedElsewhere("GUIDE", one)).toBe(true);
    expect(pressedElsewhere("GUIDE", two)).toBe(false);
    // A locked box on page 1 moves the current box back to page 1.
    click(first, one, AMOUNT);
    expect(outlined(first, one)).toEqual(["current key:amt"]);
    expect(outlined(second, two)).toEqual([]);
  } finally {
    releasePreviewBox(one);
    releasePreviewBox(two);
    leave();
  }
});

test("a click on empty paper outlines nothing on any page", () => {
  const { leave } = guideBridge();
  const [first, second] = [sheet(), sheet()];
  const [one, two] = [{}, {}];
  try {
    click(first, one, TIN1);
    click(second, two, PAPER);
    expect(outlined(first, one)).toEqual([]);
    expect(outlined(second, two)).toEqual([]);
  } finally {
    releasePreviewBox(one);
    releasePreviewBox(two);
    leave();
  }
});

test("a clicked box keeps its outline when the field it leads to takes the form's focus a moment later", () => {
  const { leave, focusInForm } = guideBridge(false);
  const page = sheet();
  const owner = {};
  try {
    focusInForm("cal");
    click(page, owner, TIN1);
    expect(outlined(page, owner)).toEqual(["current key:tin1"]);
    // The form page's reveal focuses the TIN once its window is in front: still the clicked box alone.
    focusInForm("tin1", true);
    expect(outlined(page, owner)).toEqual(["current key:tin1"]);
    // Then the filer focuses another field on the form page.
    focusInForm("fisc");
    expect(outlined(page, owner)).toEqual(["guide-p1c8"]);
  } finally {
    releasePreviewBox(owner);
    leave();
  }
});

test("a field the filer focuses on the form page is outlined again, in place of the box clicked on the preview", () => {
  const { leave, focusInForm } = guideBridge();
  const page = sheet();
  const owner = {};
  try {
    focusInForm("tin2");
    expect(outlined(page, owner)).toEqual(["guide-p1c22"]);
    click(page, owner, AMOUNT);
    expect(outlined(page, owner)).toEqual(["current key:amt"]);
    focusInForm("cal");
    expect(outlined(page, owner)).toEqual(["guide-p1c7"]);
    // Letting go of the page (Form guide off) leaves the form's own outline: the amount's row put its open box in focus.
    click(page, owner, AMOUNT);
    releasePreviewBox(owner);
    expect(outlined(page, owner)).toEqual(["guide-p2c14"]);
  } finally {
    releasePreviewBox(owner);
    leave();
  }
});

test("a click on a locked box keeps its outline when its row's open box takes the focus a moment later; another row's focus ends it", () => {
  const { leave, focusInForm, focus } = guideBridge(false);
  const page = sheet();
  const owner = {};
  try {
    focusInForm("tin2");
    click(page, owner, AMOUNT);
    expect(outlined(page, owner)).toEqual(["current key:amt"]);
    // The page's reveal of the amount's row focuses the row's first open box (focusRow): the click's own focus.
    focusInForm("atc1", true);
    expect(outlined(page, owner)).toEqual(["current key:amt"]);
    expect(focusFromPress("GUIDE", focus()!)).toBe(true);
    // The filer focuses a box of another row.
    focusInForm("rate1");
    expect(focusFromPress("GUIDE", focus()!)).toBe(false);
    expect(outlined(page, owner)).toEqual(["guide-p2c18"]);
  } finally {
    releasePreviewBox(owner);
    leave();
  }
});

test("after a click on a locked box, focusing the field focused before the click outlines it again, and the box is gone for good", () => {
  const { leave, focusInForm } = guideBridge();
  const page = sheet();
  const owner = {};
  try {
    focusInForm("tin2");
    click(page, owner, AMOUNT);
    expect(outlined(page, owner)).toEqual(["current key:amt"]);
    // The click moved the keyboard to the amount's row, so the same field again is a new focus, the filer's.
    focusInForm("tin2");
    expect(outlined(page, owner)).toEqual(["guide-p1c22"]);
    // Gone for good: a later focus in the amount's row does not bring the amount back.
    focusInForm("atc1");
    expect(currentPreviewBox("GUIDE", owner)).toBe(null);
    expect(outlined(page, owner)).toEqual(["guide-p2c14"]);
  } finally {
    releasePreviewBox(owner);
    leave();
  }
});

test("a click on an empty schedule row leads to Add row, no field: a cell of another row focused after Add row is outlined alone", () => {
  const { leave, focusInForm } = guideBridge();
  const page = sheet();
  const owner = {};
  try {
    focusInForm("tin2");
    click(page, owner, SCHEDULE_ROW_N);
    expect(outlined(page, owner)).toEqual(["current key:amt1"]);
    // Add row is pressed (a button, no field's focus), and the filer focuses row M's cell in the same table.
    focusInForm("rate1");
    expect(currentPreviewBox("GUIDE", owner)).toBe(null);
    expect(outlined(page, owner)).toEqual(["guide-p2c18"]);
  } finally {
    releasePreviewBox(owner);
    leave();
  }
});

test("a reveal the filer stops by scrolling focuses nothing: their own focus in the clicked row is outlined", () => {
  const { leave, focusInForm } = guideBridge(false);
  const page = sheet();
  const owner = {};
  try {
    focusInForm("tin2");
    click(page, owner, AMOUNT);
    expect(outlined(page, owner)).toEqual(["current key:amt"]);
    focusInForm("atc1");
    expect(outlined(page, owner)).toEqual(["guide-p2c14"]);
  } finally {
    releasePreviewBox(owner);
    leave();
  }
});

test("after a click on a box with a note or on empty paper, picking the field that has the keyboard outlines it again", () => {
  const { leave, focusInForm, pickAgain } = guideBridge();
  const page = sheet();
  const owner = {};
  try {
    focusInForm("cal");
    click(page, owner, SPECIFY);
    expect(outlined(page, owner)).toEqual(["current key:specify"]);
    pickAgain("cal");
    expect(outlined(page, owner)).toEqual(["guide-p1c7"]);
    click(page, owner, PAPER);
    expect(outlined(page, owner)).toEqual([]);
    pickAgain("cal");
    expect(outlined(page, owner)).toEqual(["guide-p1c7"]);
  } finally {
    releasePreviewBox(owner);
    leave();
  }
});

test("each preview has its own current box: a click in one never clears the other's", () => {
  const { leave } = guideBridge();
  const page = sheet();
  const [guide, other] = [{}, {}];
  try {
    click(page, guide, TIN1);
    // A click in another preview window (its paper: no form page answers it).
    click(page, other, PAPER, "OTHER");
    expect(outlined(page, guide)).toEqual(["current key:tin1"]);
    expect(pressedElsewhere("GUIDE", guide)).toBe(false);
    // That preview's page going leaves this preview's box.
    releasePreviewBox(other);
    expect(outlined(page, guide)).toEqual(["current key:tin1"]);
  } finally {
    releasePreviewBox(guide);
    releasePreviewBox(other);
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

test("spacedTextWidth follows the PDF painter's per-glyph advance plus spacing contract", () => {
  const measure = (_s: string) => 4;
  // Three one-glyph chars: 3 advances; letter spacing follows only the first two;
  // word spacing follows the one whitespace glyph. No scaling or per-word approximation enters it.
  const width = spacedTextWidth("0 0", 0.0575, 7.7298, measure);
  expect(Math.abs(width - (12 + 2 * 0.0575 + 7.7298))).toBeLessThan(1e-6);
  // Widths are measured one character at a time, so a multi-byte character is one glyph position.
  expect(spacedTextWidth("A😀", 0.5, 2, measure)).toBe(8.5);
});


test("layoutFieldLines keeps a single-line field unchanged at midY", () => {
  const measure = (s: string) => s.length * 5;
  const lines = layoutFieldLines("JUANA SANTOS", 100, 19, 109.5, 200, 9.36, false, measure);
  expect(lines).toEqual([{ text: "JUANA SANTOS", y: 109.5, paragraphEnd: true }]);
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
  expect(pre).toEqual([{ text: "VERY LONG UNBROKEN LINE THAT EXCEEDS BOX WIDTH", y: 109.5, paragraphEnd: true }]);
});

test("line layout carries explicit paragraph ends for the PDF justification rule", () => {
  const measure = (s: string) => s.length * 5;
  const lines = layoutFieldLines("one two three\nfour five", 0, 200, 100, 40, 10, true, measure);
  expect(lines.map((line) => line.text)).toEqual(["one two", "three", "four", "five"]);
  expect(lines.map((line) => line.paragraphEnd)).toEqual([false, true, false, true]);
});

test("wrap measurement includes spacing exactly like the PDF painter", () => {
  // Every glyph measures 10; spacing makes "AA BB" 64 wide (5 advances + 4 letter spaces + 1 word space),
  // so a 60-wide box cannot take the second word even though the unspaced letters are 50 wide.
  const spaced = (part: string) => spacedTextWidth(part, 1, 10, () => 10);
  expect(spaced("AA B")).toBe(53);
  expect(wrapLineByWidth("AA BB", 60, spaced)).toEqual(["AA", "BB"]);
  expect(wrapLineByWidth("AA BB", 64, spaced)).toEqual(["AA BB"]);
});

test("a zero clip height does not vertically drop a middle-anchored overflow line", () => {
  const measure = (s: string) => s.length * 5;
  const lines = layoutFieldLines("one two three four five six", 100, 0, 109.5, 40, 10, true, measure);
  expect(lines.length).toBeGreaterThan(1);
  expect(lines.length).toBe(4);
});

test("layoutFieldLines binary-searches wrap breaks so a 200-char line uses under 40 measure calls", () => {
  // Type-level check pinning SheetOp's generated camelCase fields from Rust's SheetOp (box_x, box_y, anchor_y, letter_spacing).
  const textProps: Pick<SheetOp, "boxX" | "boxY" | "anchorY" | "letterSpacing"> = { boxX: 20, boxY: 100, anchorY: 109.5, letterSpacing: 0 };
  expect(textProps.boxX).toBe(20);
  expect(textProps.boxY).toBe(100);
  expect(textProps.anchorY).toBe(109.5);
  expect(textProps.letterSpacing).toBe(0);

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

test("the canvas painter places glyphs and clips exactly on the PDF painter's box contract", () => {
  type Call = [string, ...unknown[]];
  const calls: Call[] = [];
  const widths: Record<string, number> = { A: 7, B: 7, C: 7, " ": 3 };
  const cx = {
    save: () => calls.push(["save"]),
    restore: () => calls.push(["restore"]),
    scale: (x: number, y: number) => calls.push(["scale", x, y]),
    transform: (...matrix: number[]) => calls.push(["transform", ...matrix]),
    beginPath: () => calls.push(["beginPath"]),
    rect: (x: number, y: number, w: number, h: number) => calls.push(["rect", x, y, w, h]),
    clip: () => calls.push(["clip"]),
    fillRect: (x: number, y: number, w: number, h: number) => calls.push(["fillRect", x, y, w, h]),
    fillText: (text: string, x: number, y: number) => calls.push(["fillText", text, x, y]),
    measureText: (text: string) => ({
      width: Array.from(text).reduce((sum, ch) => sum + (widths[ch] ?? 1), 0),
      fontBoundingBoxAscent: 8,
      fontBoundingBoxDescent: 2,
    }),
    font: "",
    fillStyle: "",
    textAlign: "",
    textBaseline: "",
  };
  const textOp: SheetOp = {
    kind: "text",
    x: 200,
    y: 20,
    w: 100,
    h: 30,
    fill: "",
    stroke: "",
    strokeWidth: 0,
    fillRule: "",
    href: "",
    path: "",
    matrix: [1, 0, 0, 1, 5, 6],
    face: "TestFace",
    size: 10,
    weight: 400,
    italic: false,
    boxX: 10,
    boxY: 20,
    anchorY: 50,
    anchor: 0,
    align: 0,
    letterSpacing: 0.5,
    wordSpacing: 2,
    lineHeight: 12,
    wrap: false,
    clip: true,
    colour: "#000000",
    text: "AB C",
  };
  drawPage(cx as never, {
    label: "Page 1 of 1",
    width: 600,
    height: 800,
    ops: [textOp],
    cells: [],
  }, { width: 600, height: 800 }, "#ffffff");

  const hasCall = (want: Call) => calls.some((call) => JSON.stringify(call) === JSON.stringify(want));
  expect(hasCall(["transform", 1, 0, 0, 1, 5, 6])).toBe(true);
  // The clip rectangle is the carried [box_x, box_y, w, h], not the alignment anchor x/y.
  expect(hasCall(["rect", 10, 20, 100, 30])).toBe(true);
  const glyphs = calls.filter((call) => call[0] === "fillText");
  expect(glyphs).toEqual([
    ["fillText", "A", 200, 50],
    ["fillText", "B", 207.5, 50],
    ["fillText", " ", 215, 50],
    ["fillText", "C", 220.5, 50],
  ]);
});

test("sheet font metrics expose the fractional advances the PDF painter uses", () => {
  // Arimo lowercase i at wght 400 is 455/2048em; platform measureText rounds that to a whole unit.
  expect(Math.abs((sheetGlyphAdvance("Arimo", 400, false, "i", 10) ?? 0) - 4550 / 2048) < 1e-8).toBe(true);
  expect(Math.abs((sheetGlyphAdvance("Arimo", 700, false, "i", 10) ?? 0) - 5690 / 2048) < 1e-8).toBe(true);
  expect(Math.abs((sheetGlyphAdvance("Tinos", 400, false, "i", 10) ?? 0) - 5690 / 2048) < 1e-8).toBe(true);
  expect(sheetGlyphAdvance("Arimo", 400, false, "\u2603", 10)).toBe(undefined);
});

// A group clip (bir-sheet's Clip / PopClip around a continuation strip) on the canvas: a recording context.
type ClipCall = [string, ...unknown[]];
function recordingContext(calls: ClipCall[]) {
  return {
    save: () => calls.push(["save"]),
    restore: () => calls.push(["restore"]),
    scale: (x: number, y: number) => calls.push(["scale", x, y]),
    transform: (...matrix: number[]) => calls.push(["transform", ...matrix]),
    beginPath: () => calls.push(["beginPath"]),
    moveTo: (x: number, y: number) => calls.push(["moveTo", x, y]),
    lineTo: (x: number, y: number) => calls.push(["lineTo", x, y]),
    closePath: () => calls.push(["closePath"]),
    rect: (x: number, y: number, w: number, h: number) => calls.push(["rect", x, y, w, h]),
    clip: () => calls.push(["clip"]),
    fillRect: (x: number, y: number, w: number, h: number) => calls.push(["fillRect", x, y, w, h]),
    strokeRect: (x: number, y: number, w: number, h: number) => calls.push(["strokeRect", x, y, w, h]),
    fillStyle: "",
    strokeStyle: "",
    lineWidth: 1,
  };
}

function flatOp(kind: string, x = 0, y = 0, w = 0, h = 0, matrix = [1, 0, 0, 1, 0, 0]): SheetOp {
  return {
    kind, x, y, w, h, fill: kind === "rect" ? "#000000" : "", stroke: "", strokeWidth: 0, fillRule: "", href: "", path: "",
    matrix, face: "", size: 0, weight: 0, italic: false, boxX: 0, boxY: 0, anchorY: 0, anchor: 0, align: 0,
    letterSpacing: 0, wordSpacing: 0, lineHeight: 0, wrap: false, clip: false, colour: "", text: "",
  };
}

function page(ops: SheetOp[]): SheetOpsPage {
  return { label: "Page 1 of 1", width: 600, height: 800, ops, cells: [] };
}

test("a group clip clips the strip's draws and is removed at its pop, as the PDF painter's push_clip/pop_clip", () => {
  const calls: ClipCall[] = [];
  drawPage(recordingContext(calls) as never, page([
    flatOp("clip", 10, 20, 100, 30, [1, 0, 0, 1, 5, 6]),
    flatOp("rect", 0, 0, 500, 500),
    flatOp("pop_clip"),
    flatOp("rect", 1, 2, 3, 4),
  ]), { width: 600, height: 800 }, "#ffffff");
  const names = calls.map((call) => call[0]);
  // Page save, scale, paper; the clip's own save and quadrilateral; the clipped rect in its own save; the pop's restore;
  // then the later rect, drawn after the clip's state is gone; the page restore.
  expect(names).toEqual([
    "save", "scale", "fillRect",
    "save", "beginPath", "moveTo", "lineTo", "lineTo", "lineTo", "closePath", "clip",
    "save", "transform", "fillRect", "restore",
    "restore",
    "save", "transform", "fillRect", "restore",
    "restore",
  ]);
  // The clip path is the clip rectangle mapped through the clip's matrix, in paper points.
  expect(calls.slice(5, 9)).toEqual([["moveTo", 15, 26], ["lineTo", 115, 26], ["lineTo", 115, 56], ["lineTo", 15, 56]]);
});

test("clips nest: each pop restores only its own clip", () => {
  const calls: ClipCall[] = [];
  drawPage(recordingContext(calls) as never, page([
    flatOp("clip", 0, 0, 100, 100),
    flatOp("clip", 10, 10, 20, 20),
    flatOp("rect", 0, 0, 50, 50),
    flatOp("pop_clip"),
    flatOp("rect", 60, 60, 5, 5),
    flatOp("pop_clip"),
  ]), { width: 600, height: 800 }, "#ffffff");
  // A stack of the open saves, each marked when a clip was applied inside it: a draw's clip depth is how many are marked.
  const stack: boolean[] = [];
  const atDraw: number[] = [];
  for (const call of calls) {
    if (call[0] === "save") stack.push(false);
    if (call[0] === "clip") stack[stack.length - 1] = true;
    if (call[0] === "restore") stack.pop();
    if (call[0] === "fillRect" && call[3] !== 600) atDraw.push(stack.filter(Boolean).length);
  }
  // The first rect is inside both clips; the second, after the inner pop, inside the outer one only.
  expect(atDraw).toEqual([2, 1]);
  expect(calls.filter((call) => call[0] === "save").length).toBe(calls.filter((call) => call[0] === "restore").length);
});

test("an unbalanced clip or an operation the preview does not know is an error, never a silent drop", () => {
  const draw = (ops: SheetOp[]) => () => drawPage(recordingContext([]) as never, page(ops), { width: 600, height: 800 }, "#ffffff");
  expect(draw([flatOp("pop_clip")])).toThrow();
  expect(draw([flatOp("clip", 0, 0, 1, 1)])).toThrow();
  expect(draw([flatOp("clip", 0, 0, 1, 1), flatOp("pop_clip"), flatOp("pop_clip")])).toThrow();
  expect(draw([flatOp("gradient")])).toThrow();
});

test("a sheared clip keeps its true quadrilateral", () => {
  expect(clipCorners({ x: 0, y: 0, w: 10, h: 20, matrix: [2, 0, 0.5, 1, 100, 200] })).toEqual([
    [100, 200], [120, 200], [130, 220], [110, 220],
  ]);
});

test("the preview names what it cannot draw before it mounts a page, so the error bar shows it", () => {
  const doc = (ops: SheetOp[]) => ({ pages: [page([flatOp("rect", 0, 0, 1, 1)]), page(ops)] });
  expect(sheetOpsProblem(doc([flatOp("clip", 0, 0, 1, 1), flatOp("rect", 0, 0, 1, 1), flatOp("pop_clip")]))).toBe(null);
  expect(sheetOpsProblem(doc([flatOp("pop_clip")]))).toBe("The sheet closes a clip it never opened.");
  expect(sheetOpsProblem(doc([flatOp("clip", 0, 0, 1, 1)]))).toBe("The sheet leaves a clip open at the end of a page.");
  expect(sheetOpsProblem(doc([flatOp("gradient")]))).toBe("The sheet has a drawing operation this preview does not know: gradient.");
});

// Crisp drawing on the device-pixel grid. A rasterizing context: it follows save/restore/scale/transform/resetTransform,
// and paints each fillRect's device-pixel coverage (canvas units x ratio) into a coverage map, so a test reads the pixel
// rows a line covers and whether any pixel between two touching fills is left partly uncovered.
function rasterContext(ratio: number, width: number, height: number, region?: { x0: number; y0: number; x1: number; y1: number }) {
  type M = [number, number, number, number, number, number];
  const mul = (m: M, n: M): M => [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1], m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3],
    m[0] * n[4] + m[2] * n[5] + m[4], m[1] * n[4] + m[3] * n[5] + m[5]];
  let m: M = [1, 0, 0, 1, 0, 0];
  const stack: M[] = [];
  // Coverage only inside `region` (device pixels), where the test reads it; the page itself can be millions of pixels.
  const RX = Math.floor(region?.x0 ?? 0), RY = Math.floor(region?.y0 ?? 0);
  const W = Math.ceil(region ? region.x1 - RX : 0);
  const H = Math.ceil(region ? region.y1 - RY : 0);
  const cover = new Float64Array(W * H); // per pixel, coverage by the fills (paper fill excluded)
  const paints: { fill: string; x0: number; y0: number; x1: number; y1: number }[] = [];
  let painted = 0;
  const cx = {
    fillStyle: "",
    save: () => stack.push(m),
    restore: () => { m = stack.pop() ?? [1, 0, 0, 1, 0, 0]; },
    scale: (x: number, y: number) => { m = mul(m, [x, 0, 0, y, 0, 0]); },
    transform: (a: number, b: number, c: number, d: number, e: number, f: number) => { m = mul(m, [a, b, c, d, e, f]); },
    resetTransform: () => { m = [1, 0, 0, 1, 0, 0]; },
    fillRect: (x: number, y: number, w: number, h: number) => {
      painted++;
      if (painted === 1) return; // the paper
      const x0 = (m[0] * x + m[4]) * ratio, x1 = (m[0] * (x + w) + m[4]) * ratio;
      const y0 = (m[3] * y + m[5]) * ratio, y1 = (m[3] * (y + h) + m[5]) * ratio;
      const r = { fill: String(cx.fillStyle), x0: Math.min(x0, x1), y0: Math.min(y0, y1), x1: Math.max(x0, x1), y1: Math.max(y0, y1) };
      paints.push(r);
      for (let py = Math.max(RY, Math.floor(r.y0)); py < Math.min(RY + H, Math.ceil(r.y1)); py++) {
        const fy = Math.min(py + 1, r.y1) - Math.max(py, r.y0);
        for (let px = Math.max(RX, Math.floor(r.x0)); px < Math.min(RX + W, Math.ceil(r.x1)); px++) {
          const fx = Math.min(px + 1, r.x1) - Math.max(px, r.x0);
          // A smoothing painter composites each shape alone: coverage a over coverage b leaves 1-(1-a)(1-b).
          const at = (py - RY) * W + (px - RX);
          cover[at] = 1 - (1 - cover[at]) * (1 - fx * fy);
        }
      }
    },
  };
  const covered = (px: number, py: number) => cover[(py - RY) * W + (px - RX)];
  return { cx, paints, covered };
}

function rectOp(x: number, y: number, w: number, h: number, fill: string, matrix = [1, 0, 0, 1, 0, 0]): SheetOp {
  return { ...flatOp("rect", x, y, w, h, matrix), fill };
}

// The preview's zoom steps (10% to 400% by 5) and two fit widths, on a 1x and a 2x screen.
const ZOOMS = [...Array.from({ length: 79 }, (_, i) => 10 + 5 * i), 87.3, 131.7];
// Screens from 1x to 3x, the fractional scales of Windows and Linux included.
const RATIOS = [1, 1.25, 1.5, 1.75, 2, 2.625, 3];
const SHEET = { width: 595.28, height: 841.89 };
const sheetPage = (ops: SheetOp[]): SheetOpsPage => ({ ...page(ops), width: SHEET.width, height: SHEET.height });
const sizeAt = (pct: number) => ({ width: SHEET.width * (4 / 3) * (pct / 100), height: SHEET.height * (4 / 3) * (pct / 100) });

for (const ratio of RATIOS) {
  test(`lines of one weight cover the same number of device pixel rows wherever they fall, at every zoom, on a ${ratio}x screen`, () => {
    // The sheets' own weights in sheet points (0.211 hairline to 1.264), each at 23 positions with different phases,
    // horizontal and vertical; a 0.8781 matrix as the sheets carry.
    const weights = [0.24, 0.48, 0.72, 1.44];
    const scale = 0.8781;
    const failures: string[] = [];
    {
      for (const pct of ZOOMS) {
        const ops: SheetOp[] = [];
        weights.forEach((w, wi) => {
          for (let i = 0; i < 23; i++) ops.push(rectOp(40 + wi * 120, 60 + i * 31.37 + wi * 0.173, 100, w, "#000000", [scale, 0, 0, scale, 0, 0]));
        });
        weights.forEach((w, wi) => {
          for (let i = 0; i < 23; i++) ops.push(rectOp(30 + i * 23.13 + wi * 0.211, 800 + wi * 60, w, 50, "#000000", [scale, 0, 0, scale, 0, 0]));
        });
        const size = sizeAt(pct);
        const r = rasterContext(ratio, size.width, size.height);
        drawPage(r.cx as never, sheetPage(ops), size, "#ffffff", ratio);
        const check = (from: number, side: (p: (typeof r.paints)[number]) => number, label: string) => {
          weights.forEach((_, wi) => {
            const px = r.paints.slice(from + wi * 23, from + wi * 23 + 23).map((p) => {
              // every edge on a whole pixel, and the line at least one pixel thick
              if (![p.x0, p.x1, p.y0, p.y1].every((v) => Math.abs(v - Math.round(v)) < 1e-6)) failures.push(`${label} ${pct}% ${ratio}x: off the pixel grid`);
              return Math.round(side(p));
            });
            if (Math.min(...px) < 1) failures.push(`${label} ${pct}% ${ratio}x w${wi}: thinner than a pixel`);
            const counts = [...new Set(px)];
            if (counts.length !== 1) failures.push(`${label} ${pct}% ${ratio}x w${wi}: ${counts.join(",")} pixels`);
          });
        };
        check(0, (p) => p.y1 - p.y0, "horizontal");
        check(weights.length * 23, (p) => p.x1 - p.x0, "vertical");
      }
    }
    expect(failures.slice(0, 6)).toEqual([]);
  });
}

for (const ratio of RATIOS) {
  test(`line pieces that meet a crossing line (T, cross, corners, or lines laid over each other) leave no pixel between them, every weight pair, every zoom, on a ${ratio}x screen`, () => {
    // bir-sheet ends a piece exactly at the crossing line's edge (or, joined, lays one line over the other).
    const weights = [0.211, 0.421, 0.632, 1.264, 1.354];
    const failures: string[] = [];
    for (const pct of ZOOMS) {
      const ops: SheetOp[] = [];
      // piece and line by op index; the axis the piece runs along; the ops of its cell (the cells lie apart)
      const checks: { label: string; piece: number; line: number; along: "x" | "y"; cell: [number, number] }[] = [];
      let cell = 0;
      for (const wv of weights) {
        for (const wh of weights) {
          for (const kind of ["T", "cross", "corner", "L", "over"]) {
            const cx = 40 + (cell % 12) * 44 + 0.137 * (cell % 7);
            const cy = 40 + Math.floor(cell / 12) * 38 + 0.291 * (cell % 5);
            cell++;
            const vx = cx + 13.37;
            const hy = cy + 15.123;
            const label = `${kind} v${wv} h${wh}`;
            const add = (op: SheetOp) => ops.push(op) - 1;
            const first = ops.length;
            const before = checks.length;
            if (kind === "T" || kind === "cross") {
              const v = add(rectOp(vx, cy, wv, 30, "#000000"));
              checks.push({ label, piece: add(rectOp(vx - 12, hy, 12, wh, "#000000")), line: v, along: "x", cell: [0, 0] });
              if (kind === "cross") checks.push({ label, piece: add(rectOp(vx + wv, hy, 12, wh, "#000000")), line: v, along: "x", cell: [0, 0] });
            } else if (kind === "corner") {
              // ┌ with both pieces starting at the corner, over each other there
              const v = add(rectOp(vx, hy, wv, 20, "#000000"));
              const h = add(rectOp(vx, hy, 12, wh, "#000000"));
              checks.push({ label, piece: h, line: v, along: "x", cell: [0, 0] }, { label, piece: v, line: h, along: "y", cell: [0, 0] });
            } else if (kind === "L") {
              // ┌ with the upright starting under the bar: it ends at the bar's edge, the corner pixel must be ink
              const h = add(rectOp(vx, hy, 12, wh, "#000000"));
              checks.push({ label, piece: add(rectOp(vx, hy + wh, wv, 20, "#000000")), line: h, along: "y", cell: [0, 0] });
            } else {
              const v = add(rectOp(vx, cy, wv, 30, "#000000"));
              checks.push({ label, piece: add(rectOp(vx - 12, hy, 24 + wv, wh, "#000000")), line: v, along: "x", cell: [0, 0] });
            }
            for (const c of checks.slice(before)) c.cell = [first, ops.length];
          }
        }
      }
      const size = sizeAt(pct);
      const r = rasterContext(ratio, size.width, size.height);
      drawPage(r.cx as never, sheetPage(ops), size, "#ffffff", ratio);
      // One paint per op, in op order (the paper is not recorded), on whole pixels up to float noise.
      const painted = r.paints.map((p) => ({ x0: Math.round(p.x0), x1: Math.round(p.x1), y0: Math.round(p.y0), y1: Math.round(p.y1) }));
      // [start, end) of a painted rect along an axis
      const span = (p: (typeof painted)[number], axis: "x" | "y") => (axis === "x" ? [p.x0, p.x1] : [p.y0, p.y1]);
      for (const c of checks) {
        const P = painted[c.piece];
        const L = painted[c.line];
        const across = c.along === "x" ? "y" : "x";
        const [lo, hi] = [Math.min(span(P, c.along)[0], span(L, c.along)[0]), Math.max(span(P, c.along)[1], span(L, c.along)[1])];
        // The painted rects sit on whole pixels, so a row (column) is covered where their spans join without a gap:
        // every row of the piece, from its far end across the line, is one unbroken span.
        const [a0, a1] = span(P, across);
        const near = painted.slice(c.cell[0], c.cell[1]);
        // Rows differ only where a rect's edge falls: one row per band between those edges.
        const bands = [...new Set([a0, ...near.flatMap((p) => span(p, across)).filter((v) => v > a0 && v < a1)])].sort((m, n) => m - n);
        for (const q of bands) {
          const spans = near.filter((p) => span(p, across)[0] <= q && q + 1 <= span(p, across)[1]).map((p) => span(p, c.along)).sort((m, n) => m[0] - n[0]);
          let reach = lo;
          for (const [m, n] of spans) if (m <= reach) reach = Math.max(reach, n);
          if (reach < hi) {
            failures.push(`${c.label} ${pct}% ${ratio}x: ${across} ${q} open at ${reach}`);
            break;
          }
        }
      }
    }
    expect(failures.slice(0, 6)).toEqual([]);
  });
}

for (const ratio of RATIOS) {
  test(`areas of one fill that touch leave no light pixel between them, at every zoom, on a ${ratio}x screen`, () => {
    // The 1602Q decimal column: one grey cell drawn as a 9.062 pt cell, a 0.421 pt strip and a 6.428 pt cell, edge to
    // edge, row after row; and side by side cells meeting on fractional vertical edges.
    const scale = 0.8781;
    const failures: string[] = [];
    {
      for (const pct of ZOOMS) {
        const ops: SheetOp[] = [];
        let y = 304.262 / scale;
        for (let row = 0; row < 15; row++) {
          for (const h of [9.062, 0.421, 6.428]) {
            ops.push(rectOp(511.25 / scale, y, 12.75 / scale, h / scale, "#a6a6a6", [scale, 0, 0, scale, 0, 0]));
            y += h / scale;
          }
        }
        for (let i = 0; i < 6; i++) ops.push(rectOp(100.37 + i * 13.413, 500.2, 13.413, 15.7, "#d9d9d9"));
        const size = sizeAt(pct);
        const k = (size.width / SHEET.width) * ratio;
        // A seam runs across the whole fill, so one pixel column down the grey column and one pixel row across the
        // cells meet every seam; each is painted on its own (a whole page at 400% on 2x is tens of millions of pixels).
        const inside = (x0: number, y0: number, x1: number, y1: number) => {
          const r = rasterContext(ratio, size.width, size.height, { x0, y0, x1, y1 });
          drawPage(r.cx as never, sheetPage(ops), size, "#ffffff", ratio);
          for (let py = Math.floor(y0); py < Math.ceil(y1); py++)
            for (let px = Math.floor(x0); px < Math.ceil(x1); px++)
              if (r.covered(px, py) < 1 - 1e-9) return `${pct}% at ${ratio}x: pixel ${px},${py} covered ${r.covered(px, py).toFixed(3)}`;
          return null;
        };
        const mid = (lo: number, hi: number) => Math.floor(((lo + hi) / 2) * k);
        // Inside the outer edges by a pixel, so only the shared edges are read.
        const cx0 = mid(511.25, 524);
        const a = inside(cx0, Math.ceil(304.262 * k) + 1, cx0 + 1, Math.floor(y * scale * k) - 1);
        const ry = mid(500.2, 515.9);
        const b = inside(Math.ceil(100.37 * k) + 1, ry, Math.floor((100.37 + 6 * 13.413) * k) - 1, ry + 1);
        if (a) failures.push(`column ${a}`);
        if (b) failures.push(`cells ${b}`);
      }
    }
    expect(failures.slice(0, 6)).toEqual([]);
  });
}

for (const ratio of RATIOS) {
  test(`a sub-pixel gap the sheet leaves inside one fill, and a sliver between a line and an area, show no light pixel, on a ${ratio}x screen`, () => {
    // From 1601FQ page 1: a decimal cell, its 0.42 pt strip, then the next cell 0.105 pt further down (#808080); and a
    // 1.26 pt black rule, a 0.105 pt grey sliver under it, then a grey cell (#bfbfbf).
    const ops: SheetOp[] = [
      rectOp(271.485, 309.32, 12.223, 9.062, "#808080"),
      rectOp(271.485, 318.382, 12.223, 0.4215, "#808080"),
      rectOp(271.485, 318.9089, 12.223, 6.0062, "#808080"),
      rectOp(44.997, 689.23, 87.792, 0.1053, "#bfbfbf"),
      rectOp(44.997, 689.3353, 87.792, 9.062, "#bfbfbf"),
      rectOp(44.997, 687.9655, 505.259, 1.2645, "#000000"),
    ];
    const failures: string[] = [];
    {
      for (const pct of ZOOMS) {
        const size = sizeAt(pct);
        const k = (size.width / SHEET.width) * ratio;
        // Welded while the gap is under half a device pixel; past that the gap is the sheet's own, drawn as it is.
        const column = (x: number, top: number, bottom: number, label: string) => {
          const px = Math.floor(x * k);
          const y0 = Math.ceil(top * k) + 1;
          const y1 = Math.floor(bottom * k) - 1;
          if (y1 <= y0) return;
          const r = rasterContext(ratio, size.width, size.height, { x0: px, y0, x1: px + 1, y1 });
          drawPage(r.cx as never, sheetPage(ops), size, "#ffffff", ratio);
          for (let py = y0; py < y1; py++) if (r.covered(px, py) < 1 - 1e-9) return failures.push(`${label} ${pct}% at ${ratio}x: pixel row ${py}`);
        };
        if (0.1054 * k < 0.5) column(277.6, 309.32, 324.9151, "gap");
        column(88.9, 687.9655, 698.3973, "sliver");
      }
    }
    expect(failures.slice(0, 6)).toEqual([]);
  });
}

test("snapping: a hairline never thins below a pixel, areas keep their shared edges, the thin side of ink is the line", () => {
  expect(snapSpan(10.31, 10.59, true)).toEqual([10, 11]); // a 0.28 px hairline (0.21 pt at 1x)
  expect(snapSpan(10.6, 11.72, true)).toEqual([11, 12]); // 1.12 px -> 1 px, wherever it falls
  expect(snapSpan(10.2, 11.32, true)).toEqual([10, 11]);
  expect(snapSpan(3.2, 7.7, false)).toEqual([3, 8]); // an area rounds each edge
  expect(snapSpan(7.7, 9.1, false)).toEqual([8, 9]); // its neighbour starts where it ended
  expect(snapSpan(5.2, 5.4, false)).toEqual([5, 6]); // a sliver of an area keeps one pixel
  expect(isInk("#000000")).toBe(true);
  expect(isInk("#666")).toBe(true);
  expect(isInk("#a6a6a6")).toBe(false);
  expect(isInk("#d9d9d9")).toBe(false);
});

test("without a pixel ratio the page keeps its exact geometry (the rendered-parity shots compare it with the PDF)", () => {
  const r = rasterContext(1, 600, 800);
  drawPage(r.cx as never, { ...page([rectOp(10.3, 20.7, 100.2, 0.24, "#000000")]), width: 600, height: 800 }, { width: 600, height: 800 }, "#ffffff");
  expect(r.paints[0]).toEqual({ fill: "#000000", x0: 10.3, y0: 20.7, x1: 10.3 + 100.2, y1: 20.7 + 0.24 });
});

test("an area meets the line along its side; the other edges of a run land together, none moved a pixel or more", () => {
  const ops = [
    // A: a 0.33 px line from 10.45 to 10.78 (drawn on pixel 10), an area ending at its start, one starting at its end.
    rectOp(10.45, 0, 0.33, 50, "#000000"),
    rectOp(0, 0, 10.45, 40, "#d9d9d9"),
    rectOp(10.78, 0, 20, 40, "#d9d9d9"),
    // E: a line from 18.05 to 19 (pixel 18), then areas from 19.9, 20.35 and 20.8: one run 0.9 px from the line.
    rectOp(18.05, 60, 0.95, 50, "#000000"),
    rectOp(19.9, 60, 0.45, 10, "#bfbfbf"),
    rectOp(20.35, 60, 0.45, 10, "#bfbfbf"),
    rectOp(20.8, 60, 5, 10, "#bfbfbf"),
  ];
  const edges = pageEdges(ops, 1);
  const at = (i: number) => snapRect(ops[i], 1, false, edges);
  const end = (i: number) => (at(i)?.x ?? 0) + (at(i)?.w ?? 0);
  // A: each meets the line on its own side, the line keeps its pixel.
  expect([end(1), at(2)?.x]).toEqual([10, 11]);
  // E: the area beside the line meets it (moved 0.9 px); the run's other edges land on the boundary nearest its middle,
  // never on the line's (1.8 px away); the 0.45 px sliver between welds to nothing and is drawn as it is.
  expect([at(4)?.x, end(4), at(5), at(6)?.x]).toEqual([19, 20, null, 20]);
  // An area that a line only touches at a corner meets its neighbour, not the line: the 1602Q cell at 133 pt beside a
  // rule ending at the cell's top.
  const corner = [rectOp(132.789, 669.31, 0.422, 41.627, "#000000"), rectOp(44.997, 710.937, 88.003, 15.612, "#d9d9d9"), rectOp(133, 720.42, 12.539, 6.129, "#d9d9d9")];
  const e3 = pageEdges(corner, 2.6667);
  const [left, right] = [snapRect(corner[1], 2.6667, false, e3), snapRect(corner[2], 2.6667, false, e3)];
  expect((left?.x ?? 0) + (left?.w ?? 0)).toBe(right?.x);
  // A line along only part of an area's side (0619E): the area meets its neighbour, not the line.
  const part = [rectOp(268.89, 136.1, 0.42, 11.4, "#000000"), rectOp(255.51, 132.98, 13.54, 9.7, "#d9d9d9"), rectOp(269.05, 132.98, 13.53, 9.7, "#d9d9d9")];
  const e4 = pageEdges(part, 3.3333);
  const [p1, p2] = [snapRect(part[1], 3.3333, false, e4), snapRect(part[2], 3.3333, false, e4)];
  expect((p1?.x ?? 0) + (p1?.w ?? 0)).toBe(p2?.x);
});

test("the preview draws on its own window's pixel grid, falling back to the main screen's where the window reports none", () => {
  expect(windowPixelRatio(2, 1)).toBe(2); // the preview moved to a 2x screen while the main window is on a 1x one
  expect(windowPixelRatio(1.5, 2)).toBe(1.5);
  expect(windowPixelRatio(null, 2)).toBe(2); // off the desktops, or before the window shows
  expect(windowPixelRatio(undefined, 1.25)).toBe(1.25);
  expect(windowPixelRatio(0, 3)).toBe(3);
});

test("the window's scale changes the canvases only when the scale itself does, not on a move, resize or focus change", () => {
  const state = signal<{ scaleFactor: number; x: number; focused: boolean } | null>({ scaleFactor: 2, x: 0, focused: true });
  const main = signal(1);
  const scale = windowScale(() => state(), () => main());
  const seen: number[] = [];
  effect(() => { seen.push(scale()); });
  state.set({ scaleFactor: 2, x: 140, focused: true }); // moved
  state.set({ scaleFactor: 2, x: 140, focused: false }); // lost focus
  main.set(2); // the main window's screen: not this window's
  expect(seen).toEqual([2]);
  state.set({ scaleFactor: 1.5, x: 140, focused: false }); // moved to another screen
  expect(seen).toEqual([2, 1.5]);
  state.set(null); // closed or not yet shown: the main screen's
  expect(seen).toEqual([2, 1.5, 2]);
});

test("a clip that fails while it is being made is undone too, and a failing pixel grid leaves nothing saved", () => {
  const calls: ClipCall[] = [];
  const cx = { ...recordingContext(calls), clip: () => { throw new Error("clip failed"); }, resetTransform: () => calls.push(["resetTransform"]) };
  expect(() => drawPage(cx as never, page([flatOp("clip", 0, 0, 100, 100), flatOp("pop_clip")]), { width: 600, height: 800 }, "#ffffff", 2)).toThrow();
  expect(calls.filter((c) => c[0] === "save").length).toBe(calls.filter((c) => c[0] === "restore").length);
  const before: ClipCall[] = [];
  // A rect without a matrix: working out the pixel grid fails, before anything is saved.
  const bad = page([{ ...rectOp(0, 0, 10, 10, "#000000"), matrix: null as never }]);
  expect(() => drawPage(recordingContext(before) as never, bad, { width: 600, height: 800 }, "#ffffff", 2)).toThrow();
  expect(before.filter((c) => c[0] === "save").length).toBe(0);
});

test("a draw that throws mid-page restores the clips it opened before the error leaves drawPage", () => {
  const calls: ClipCall[] = [];
  const cx = { ...recordingContext(calls), drawImage: () => { throw new Error("image failed"); }, resetTransform: () => calls.push(["resetTransform"]) };
  const img = { ...flatOp("image", 0, 0, 10, 10), href: "x.png" };
  expect(() => drawPage(cx as never, page([flatOp("clip", 0, 0, 100, 100), flatOp("clip", 5, 5, 50, 50), img, flatOp("pop_clip"), flatOp("pop_clip")]),
    { width: 600, height: 800 }, "#ffffff")).toThrow();
  expect(calls.filter((c) => c[0] === "save").length).toBe(calls.filter((c) => c[0] === "restore").length);
});
