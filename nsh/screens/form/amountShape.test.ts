// Every peso box of a form reads in one shape, the one the form files: two decimals, or whole pesos on the three forms that
// file whole pesos. What a box takes (its `w` and `e`) does not decide how it reads.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { createDemoTaxpayer, DEMO, warmForms } from "../../bir/testing";
import type { SchemaColumn, SchemaField } from "./contract";
import { shownPesos } from "./controls/model";
import { FormSession } from "./session";

warmForms();

const WHOLE = ["1701MS", "1702MX", "1702RT"];
/** The forms with boxes that take whole pesos beside boxes that take centavos, or that take centavos and file whole pesos. */
const MIXED = ["1700", "1701", "1701A", "1701MS", "1701Q", "1702EX", "1702Q", "2200C", "2552"];

function pesoBoxes(s: FormSession): (SchemaField | SchemaColumn)[] {
  return s.schema!.parts.flatMap((p) => p.items).flatMap((it) => [...(it.f ?? []), ...(it.cols ?? [])]).filter((f) => f.t === "money");
}

test("the forms: 44, and each reads its pesos in the one shape it files", async () => {
  createDemoTaxpayer();
  const codes = bir.screen_forms_index().map((f) => f.c);
  expect(codes.length).toBe(44);
  const mixed: string[] = [];
  const wrong: string[] = [];
  for (const formCode of codes) {
    const s = new FormSession({ tin: DEMO.tin, formCode, year: 0, period: 0, mode: "sample" });
    await s.open();
    await s.idle();
    const boxes = pesoBoxes(s);
    const want = WHOLE.includes(formCode) ? "1,234,567" : "1,234,567.00";
    if (boxes.some((f) => shownPesos("1234567", f) !== want || shownPesos("1234567.89", f) !== "1,234,567.89" || shownPesos("", f) !== "")) wrong.push(formCode);
    // The sample return's own amounts, as the page shows them.
    for (const f of boxes) {
      if (!("k" in f)) continue;
      const shown = s.shownOf(f.k);
      // 1602Q prints a rate ("20%") in two boxes of an amount column.
      if (/^\d+%$/.test(shown)) continue;
      if (shown !== "" && !(WHOLE.includes(formCode) ? /^-?[\d,]+(\.\d\d)?$/ : /^-?[\d,]+\.\d\d$/).test(shown)) wrong.push(`${formCode} ${f.k} ${shown}`);
    }
    if (boxes.some((f) => !!f.w !== !!f.wp)) mixed.push(formCode);
    s.dispose();
  }
  expect(wrong).toEqual([]);
  for (const code of MIXED) expect(mixed).toContain(code);
}, 600_000);
