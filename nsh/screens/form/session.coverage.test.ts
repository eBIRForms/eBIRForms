// Form guide coverage on every form, by code: each box the sheet prints a value into (forms/print-boxes.json, kept equal
// to the sheets by print_boxes_match_the_sheets) is resolved as the preview resolves it. It leads to its field, to the
// answer that opens a shut field (a gate), or to its schedule's Add row; a box with no guide box must be one whose value
// no editor field shows (forms/print-key-exceptions.json, forms/print-key-joins.json no_field). The per-form totals are
// committed in forms/form-guide-coverage.json (the boxes with no guide box counted by reason).
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { FormSession } from "./session";
import printBoxes from "../../../forms/print-boxes.json";
import exceptions from "../../../forms/print-key-exceptions.json";
import joins from "../../../forms/print-key-joins.json";
import committed from "../../../forms/form-guide-coverage.json";

warmForms();

/** old_own_key: the boxes whose printed key is itself a field the page draws — the most a build without print_keys joins,
 *  gate targets and Add row targets could guide. */
type Totals = { printed: number; field: number; gate: number; add_row: number; note: Record<string, number>; none: number; old_own_key: number };

function noFieldReason(code: string, key: string): string {
  const exception = (exceptions as unknown as Record<string, Record<string, string>>)[code]?.[key];
  if (exception) return exception;
  const family = (joins as unknown as { no_field: Record<string, { why: string; keys: string[] }> }).no_field[code];
  return family?.keys.includes(key) ? family.why : "";
}

for (const code of Object.keys(printBoxes as object)) {
  test(`${code}: every printed box has a guide box: its field, its gate, its Add row, or a note saying why no field shows it`, async () => {
    createDemoTaxpayer();
    const form = bir.screen_forms_index().find((f) => f.c === code)!;
    const boxes = (printBoxes as unknown as Record<string, [string, string, number][]>)[code];
    const s = new FormSession({ tin: DEMO.tin, formCode: code, year: 2025, period: form.freq === "Annual" ? 0 : 1, mode: "return" });
    const totals: Totals = { printed: boxes.length, field: 0, gate: 0, add_row: 0, note: {}, none: 0, old_own_key: 0 };
    const missing: string[] = [];
    try {
      expect(await s.open()).toBe(null);
      await s.idle();
      for (const [cell, key] of boxes) {
        const target = s.resolvePreviewCell(cell, key);
        if (s.itemIdForKey(key)) totals.old_own_key++;
        if (target?.note !== undefined) {
          totals.note[target.note] = (totals.note[target.note] ?? 0) + 1;
          // A note only for a box no editor field shows, with its reason on the list.
          if (!noFieldReason(code, key)) missing.push(`${cell} ${key}: a note, yet no exception`);
        } else if (target?.gate) totals.gate++;
        else if (target?.focusKey?.startsWith("add-row:")) totals.add_row++;
        else if (target) totals.field++;
        else {
          totals.none++;
          missing.push(`${cell} ${key}: nothing on hover`);
        }
      }
    } finally {
      s.dispose();
    }
    expect(missing).toEqual([]);
    expect([code, totals]).toEqual([code, (committed as unknown as Record<string, Totals>)[code]]);
  }, 120_000);
}

/** Opens `code`, resolves every printed box `pick` chooses, and returns the ones with no guide box. */
async function unguided(code: string, period: number, pick: (cell: string, key: string) => boolean): Promise<{ checked: number; none: string[] }> {
  createDemoTaxpayer();
  const s = new FormSession({ tin: DEMO.tin, formCode: code, year: 2025, period, mode: "return" });
  try {
    expect(await s.open()).toBe(null);
    await s.idle();
    const boxes = ((printBoxes as unknown as Record<string, [string, string, number][]>)[code] ?? []).filter(([cell, key]) => pick(cell, key));
    // The owner's boxes each lead to the form: a field, a gate or an Add row, never only a note.
    const leads = (cell: string, key: string) => {
      const target = s.resolvePreviewCell(cell, key);
      return target !== null && target.note === undefined;
    };
    return { checked: boxes.length, none: boxes.filter(([cell, key]) => !leads(cell, key)).map(([cell, key]) => `${cell} ${key}`) };
  } finally {
    s.dispose();
  }
}

test("the owner's 1702Q boxes: items 8, 9, 13A, 14 to 25 and Schedules 1 to 4 (both columns) each have a guide box", async () => {
  const page1 = ["p1c37", "p1c38", "p1c40", "p1c41", "p1c52", ...[57, 59, 61, 63, 65, 67, 69, 71, 73, 75, 77, 79].map((n) => `p1c${n}`)];
  const result = await unguided("1702Q", 1, (cell, key) => page1.includes(cell) || /^derived:Sched[1-4]:|^frm1702q:Sched4:|^derived:sched[123]_rate/.test(key));
  // 5 (items 8, 9, 13A) + 12 (items 14-25) + 25 (Schedule 1) + 13 (Schedule 2) + 6 (Schedule 3) + 11 (Schedule 4).
  expect(result.checked).toBe(72);
  expect(result.none).toEqual([]);
});

test("the owner's 1600WP boxes: item 11 leads to its locked No, and every Part II box has a guide box", async () => {
  createDemoTaxpayer();
  const s = new FormSession({ tin: DEMO.tin, formCode: "1600WP", year: 2025, period: 1, mode: "return" });
  try {
    expect(await s.open()).toBe(null);
    await s.idle();
    // Item 11: the official program disables the choice at load and files No; the page draws it locked on No with
    // that note, and both printed boxes lead to it.
    const item11 = s.itemIdForKey("frm1600WP:SpecialLaw_1");
    expect(item11).toBeTruthy();
    expect(s.resolvePreviewCell("p1c28", "frm1600WP:SpecialLaw_1")?.rowId).toBe(item11);
    expect(s.resolvePreviewCell("p1c29", "frm1600WP:SpecialLaw_2")?.rowId).toBe(item11);
    expect(s.box("frm1600WP:SpecialLaw_2").value()).toBe("true");
    expect(s.box("frm1600WP:SpecialLaw_1").locked()).toBe(true);
    expect(s.row(item11!)().notes).toContain("This form always files No for item 11.");
  } finally {
    s.dispose();
  }
  // Part II: items 12 to 16 with the WB191-WB194 lines, and the attachment's period, payor TIN, schedule rows and total
  // of tax withheld.
  const partII = new Set([32, 34, 37, 39, 42, 44, 47, 49, 51, 52, 53, 54, 55, 56, 57, 58, 62, 63, 64, 65, 66, 67, 68, 70, 72, 74].map((n) => `p1c${n}`));
  const result = await unguided("1600WP", 1, (cell, key) => partII.has(cell) || /dtSched:|^derived:sched_seq/.test(key));
  expect(result.checked).toBe(26 + 49);
  expect(result.none).toEqual([]);
});

test("a printed box no editor field shows gives its note on hover, and a press leaves the form as it is", async () => {
  createDemoTaxpayer();
  const s = new FormSession({ tin: DEMO.tin, formCode: "1601C", year: 2025, period: 1, mode: "return" });
  try {
    expect(await s.open()).toBe(null);
    await s.idle();
    const target = s.resolvePreviewCell("p1c0", "frm1601c:txtAgency37");
    expect(target?.note).toBe("Filled in when the tax is paid at the bank or the BIR office; the official form keeps it shut.");
    expect(target?.rowId).toBe("");
    expect(s.focusPreviewTarget(target!)).toBe(false);
    expect(s.resolvePreviewCell("p1c0", "txtTaxAgentNo")?.note).toBe("For a tax agent's accreditation; the official form keeps it shut.");
  } finally {
    s.dispose();
  }
});
