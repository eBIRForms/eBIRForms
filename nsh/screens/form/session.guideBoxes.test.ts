// Form guide boxes on every form, by code: hovering a printed box on the print preview draws one guide box per place its
// field or table row sits in on the page (SheetCanvas guidePlaces), and no guide box covers a printed box that is not
// its own: another row's box, another item's box, or a label cell. The one label a guide box may cover is a caption
// inside its own line, with its own boxes on both sides at the same height (1700's "b. Employer's TIN", between a row's
// second name line and its TIN). Every cell's place is read from forms/print-box-rects.json, kept equal to the sheets by
// print_box_rects_match_the_sheets.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { FormSession } from "./session";
import { computeHit, currentPreviewBox, formGuideShown, overlaps, pressPreviewBox, releasePreviewBox, type HoveredHighlight } from "../print/SheetCanvas";
import { guideFocusFor } from "../print/focusBridge";
import type { SheetCell, SheetOpsPage } from "../print/native";
import printBoxRects from "../../../forms/print-box-rects.json";

warmForms();

/** [page, cell id, writer key ("" for a cell the preview does not hover), x, y, w, h] in form-page points. */
type Entry = [number, string, string, number, number, number, number];

/** Each page of `code`'s sheet: every cell, the hovered ones with their writer key. */
function pagesOf(code: string): SheetCell[][] {
  const pages: SheetCell[][] = [];
  for (const [page, id, writerKey, x, y, w, h] of (printBoxRects as unknown as Record<string, Entry[]>)[code]) {
    (pages[page - 1] ??= []).push({ id, writerKey, x, y, w, h });
  }
  return pages.filter(Boolean);
}

/** The preview's page: its hovered cells, at scale 1 (display units are form-page points). */
function previewPage(cells: SheetCell[]): SheetOpsPage {
  return { label: "", width: 1000, height: 1400, ops: [], cells: cells.filter((cell) => cell.writerKey) };
}

const SIZE = { width: 1000, height: 1400 };

/** Opens `code` as a return the way the coverage test does; `run` gets the open session. */
async function withSession<T>(code: string, run: (s: FormSession) => T | Promise<T>): Promise<T> {
  createDemoTaxpayer();
  const form = bir.screen_forms_index().find((f) => f.c === code)!;
  const s = new FormSession({ tin: DEMO.tin, formCode: code, year: 2025, period: form.freq === "Annual" ? 0 : 1, mode: "return" });
  try {
    expect(await s.open()).toBe(null);
    await s.idle();
    return await run(s);
  } finally {
    s.dispose();
  }
}

/** The printed boxes a guide box covers that are not its own (a caption inside its own line excepted). */
function strayUnder(rect: { x: number; y: number; w: number; h: number }, own: SheetCell[], cells: SheetCell[]): SheetCell[] {
  const inside = own.filter((cell) => overlaps(rect, cell));
  const sameHeight = (a: SheetCell, b: SheetCell) => a.y < b.y + b.h - 1 && b.y < a.y + a.h - 1;
  return cells.filter((cell) => {
    if (own.includes(cell) || !overlaps(rect, cell) || inside.some((mine) => overlaps(mine, cell))) return false;
    if (cell.writerKey) return true;
    const line = inside.filter((mine) => sameHeight(mine, cell));
    const flanked = line.some((mine) => mine.x + mine.w <= cell.x + 2) && line.some((mine) => mine.x >= cell.x + cell.w - 2);
    return !flanked;
  });
}

/** A call into JS has a CPU budget, so a long sweep (1701) hands the turn back every 100 ms, on any machine's speed. */
let resumedAt = Date.now();
async function breathe(): Promise<void> {
  if (Date.now() - resumedAt < 100) return;
  await new Promise((resolve) => setTimeout(resolve, 0));
  resumedAt = Date.now();
}

/** Hovers every printed box of every page of `code` and lists each guide box that covers a printed box not its own. */
async function strayGuideBoxes(s: FormSession, code: string): Promise<{ drawn: number; stray: string[] }> {
  let drawn = 0;
  const stray: string[] = [];
  for (const [index, cells] of pagesOf(code).entries()) {
    const page = previewPage(cells);
    const groupOf = new Map<SheetCell, string | undefined>();
    for (const cell of page.cells) {
      await breathe();
      groupOf.set(cell, s.resolvePreviewCell(cell.id, cell.writerKey)?.groupId);
    }
    const seen = new Set<string>();
    for (const cell of page.cells) {
      await breathe();
      if (seen.has(groupOf.get(cell) ?? "")) continue;
      const hit = computeHit({ x: cell.x + cell.w / 2, y: cell.y + cell.h / 2 }, page, SIZE, code);
      if (!hit || seen.has(hit.groupId)) continue;
      seen.add(hit.groupId);
      const own = page.cells.filter((c) => groupOf.get(c) === hit.groupId);
      for (const rect of hit.rects) {
        drawn++;
        const covered = strayUnder(rect, own.length ? own : [cell], cells);
        if (covered.length) stray.push(`page ${index + 1} ${hit.groupId}: ${covered.map((c) => c.writerKey || `${c.id} (label)`).join(", ")}`);
      }
    }
  }
  return { drawn, stray };
}

for (const code of Object.keys(printBoxRects as object)) {
  test(`${code}: no guide box covers a printed box that is not its own (another row's, another item's, a label cell)`, async () => {
    const { drawn, stray } = await withSession(code, (s) => strayGuideBoxes(s, code));
    expect(drawn).toBeGreaterThan(0);
    expect(stray).toEqual([]);
  }, 120_000);
}

/** The rectangle round the named cells of `cells`. */
function around(cells: SheetCell[], ids: string[]): { x: number; y: number; w: number; h: number } {
  const picked = cells.filter((cell) => ids.includes(cell.id));
  expect(picked.length).toBe(ids.length);
  const x = Math.min(...picked.map((c) => c.x));
  const y = Math.min(...picked.map((c) => c.y));
  return { x, y, w: Math.max(...picked.map((c) => c.x + c.w)) - x, h: Math.max(...picked.map((c) => c.y + c.h)) - y };
}

const boxesOf = (hit: HoveredHighlight | null) => (hit?.rects ?? []).map(({ x, y, w, h }) => ({ x, y, w, h }));

test("1700 Schedule 1: each employer row lights its name and TIN band and its own Continuation amounts, two boxes", async () => {
  await withSession("1700", (s) => {
    const cells = pagesOf("1700")[1];
    const page = previewPage(cells);
    const center = (id: string) => {
      const cell = cells.find((c) => c.id === id)!;
      return { x: cell.x + cell.w / 2, y: cell.y + cell.h / 2 };
    };
    // Row n: name line 1, name line 2 and TIN up top; c, d and e in "Continuation of Schedule 1" row n.
    const rows = [
      { name: "p2c73", band: ["p2c73", "p2c74", "p2c76"], amounts: ["p2c97", "p2c98", "p2c99"] },
      { name: "p2c78", band: ["p2c78", "p2c79", "p2c81"], amounts: ["p2c101", "p2c102", "p2c103"] },
      { name: "p2c83", band: ["p2c83", "p2c84", "p2c86"], amounts: ["p2c105", "p2c106", "p2c107"] },
      { name: "p2c88", band: ["p2c88", "p2c89", "p2c91"], amounts: ["p2c109", "p2c110", "p2c111"] },
    ];
    const groups = new Set<string>();
    rows.forEach((row, index) => {
      const byName = computeHit(center(row.name), page, SIZE, "1700");
      // Row n of the table (no row added yet: each leads to the table's Add row).
      expect(byName?.groupId.endsWith(`:${index}`)).toBe(true);
      groups.add(byName!.groupId);
      expect(boxesOf(byName)).toEqual([around(cells, row.band), around(cells, row.amounts)]);
      // Its amount leads to the same row and lights the same two boxes.
      const byAmount = computeHit(center(row.amounts[0]), page, SIZE, "1700");
      expect(byAmount?.groupId).toBe(byName?.groupId);
      expect(boxesOf(byAmount)).toEqual(boxesOf(byName));
    });
    expect(groups.size).toBe(4);
  });
});

test("a focused box's guide focus names its row, and only the field a preview click's reveal focused is the click's (1701A item 43A)", async () => {
  await withSession("1701A", (s) => {
    const target = s.resolvePreviewCell("p2c39", "derived:amount_43A")!;
    const key = target.focusKey!;
    expect(key).toBeTruthy();
    // The page's controls: the field reports its focus; the table's Add row button reports none.
    s.registerFocus(key, () => s.focus(key));
    s.registerFocus(`add-row:${target.rowId}`, () => {});
    // The reveal of a preview click focuses the field: the click's own focus, in the row the click revealed.
    s.focusRevealed(target.rowId, key, true);
    expect(guideFocusFor("1701A")?.key).toBe(key);
    expect(guideFocusFor("1701A")?.row).toBe(target.rowId);
    expect(guideFocusFor("1701A")?.reveal).toBe(true);
    // The filer's own focus of the same field.
    s.blur(key);
    s.focus(key);
    expect(guideFocusFor("1701A")?.reveal).toBeFalsy();
    // A reveal that puts the keyboard on Add row focuses no field: the focus after it is the filer's.
    s.blur(key);
    s.focusRevealed(target.rowId, `add-row:${target.rowId}`, true);
    s.focus(key);
    expect(guideFocusFor("1701A")?.reveal).toBeFalsy();
    // A step's reveal (not a preview click) marks nothing either.
    s.blur(key);
    s.focusRevealed(target.rowId, key, false);
    expect(guideFocusFor("1701A")?.reveal).toBeFalsy();
  });
});

test("a click on locked item 45 keeps item 43's box the form's keyboard: pressing or typing in 43 again gives it the outline back, once (1701A)", async () => {
  await withSession("1701A", (s) => {
    const owner = {};
    const item43 = s.resolvePreviewCell("p2c39", "derived:amount_43A")!;
    const item45 = s.resolvePreviewCell("p2c45", "derived:amount_45A")!;
    const key = item43.focusKey!;
    const click = (target: typeof item43) => pressPreviewBox("1701A", owner, { groupId: target.groupId, target, rects: [], cells: [] });
    const seq = () => guideFocusFor("1701A")!.seq;
    try {
      // The app's order of events: the box reports its focus once, and nothing more while the preview is in front.
      s.focus(key);
      expect(formGuideShown("1701A")).toBe(true);
      const before = seq();
      s.picked(key);
      expect(seq()).toBe(before);
      click(item45);
      expect(currentPreviewBox("1701A", owner)?.groupId).toBe(item45.groupId);
      expect(formGuideShown("1701A")).toBe(false);
      // A box without the keyboard says nothing here: its own focus follows.
      s.picked("frm1701A:txt41A");
      expect(formGuideShown("1701A")).toBe(false);
      s.picked(key);
      expect(formGuideShown("1701A")).toBe(true);
      expect(currentPreviewBox("1701A", owner)).toBe(null);
      expect(guideFocusFor("1701A")?.key).toBe(key);
      expect(guideFocusFor("1701A")?.reveal).toBeFalsy();
      // Typing on brings nothing into view again, until the next click on the preview.
      const after = seq();
      s.picked(key);
      expect(seq()).toBe(after);
      pressPreviewBox("1701A", owner, null);
      expect(formGuideShown("1701A")).toBe(false);
      s.picked(key);
      expect(formGuideShown("1701A")).toBe(true);
    } finally {
      releasePreviewBox(owner);
    }
  });
});
