// Whole-number entry: where the official page's key filter takes digits only (wholenumber), the box is drawn whole: it
// takes no centavos, and a value saved with centavos loads and stays as it was saved. Where the official filter takes a
// decimal point, the box takes one: it keeps the centavos, or makes whole pesos when left where the official box does.
import { expect, test } from "nsh/test";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import type { FormSchema, SchemaField } from "./contract";
import { FormSession, type FormTarget } from "./session";

warmForms();

const at = (formCode: string, year: number, period: number): FormTarget => ({ tin: DEMO.tin, formCode, year, period, mode: "return" });

async function opened(target: FormTarget): Promise<FormSession> {
  createDemoTaxpayer();
  const s = new FormSession(target);
  expect(await s.open()).toBe(null);
  await s.idle();
  return s;
}

/** The box's whole flag and how it takes a point, a field's or its schedule column's. */
function entryOf(schema: FormSchema | null | undefined, key: string): { whole: boolean; entry?: SchemaField["e"] } | undefined {
  for (const part of schema?.parts ?? []) {
    for (const item of part.items) {
      const field = (item.f ?? []).find((f) => f.k === key);
      if (field) return { whole: !!field.w, entry: field.e };
      for (const row of item.keys ?? []) {
        const c = row.indexOf(key);
        if (c >= 0) return { whole: !!item.cols?.[c]?.w, entry: item.cols?.[c]?.e };
      }
    }
  }
  return undefined;
}

test("1701A item 36: a whole-peso box; centavos saved in it load and stay as saved", async () => {
  const s = await opened(at("1701A", 2024, 1));
  const k = "frm1701A:txt36A";
  expect(entryOf(s.schema, k)).toEqual({ whole: true, entry: "digits" });
  // Part IV.A opens once the graduated rates and an ATC are picked.
  s.choose({ "frm1701A:optTaxType_1": "true" });
  s.choose({ "frm1701A:optATC_1": "true" });
  await s.idle();
  s.edit(k, "5000");
  s.flush();
  await s.idle();
  s.blur(k);
  await s.idle();
  expect(s.shownOf(k)).toBe("5,000.00");
  expect(JSON.stringify(s.draft())).not.toContain("5000.00");
  // A value with centavos (saved before the box took whole pesos only) is not rounded or refused.
  s.edit(k, "1234567.89");
  s.flush();
  await s.idle();
  s.blur(k);
  await s.idle();
  expect(s.shownOf(k)).toBe("1,234,567.89");
  expect(JSON.stringify(s.draft())).toContain("1234567.89");
  s.dispose();
}, 120_000);

test("1701 Part VIII item 6: the hint and Use it write the amount as the box does", async () => {
  const s = await opened(at("1701", 2025, 0));
  const [from, to] = ["frm1701:txtPg4IPart7_8A", "frm1701:txtPg4IPart8_6A"];
  s.choose({ "frm1701:rdoPg1I7ATC_II012": "true" });
  await s.idle();
  s.edit(from, "300000");
  s.flush();
  await s.idle();
  const row = (s as unknown as { keyIndex: Map<string, string> }).keyIndex.get(to)!;
  expect(s.row(row)().from).toBe("From Part VII item 8: ₱300,000.00");
  s.useFrom(row);
  await s.idle();
  expect(s.shownOf(to)).toBe("300,000.00");
  s.dispose();
}, 120_000);

test("a note under a whole-peso box writes its amounts as the box does", async () => {
  const s = await opened(at("1701A", 2024, 1));
  const k = "frm1701A:txt36A";
  s.choose({ "frm1701A:optTaxType_1": "true" });
  s.choose({ "frm1701A:optATC_1": "true" });
  await s.idle();
  s.outsideKept(k, "7000", "5,000");
  expect(s.boxMessageOf(k)).toBe("Item 36: you typed 7,000.00; the return now holds 5,000.00.");
  s.leftUnreadable(k, "12a", "5,000");
  expect(s.boxMessageOf(k)).toBe("Item 36: 12a is not an amount. The box kept 5,000.00.");
  s.leftUnreadable(k, "12a", "");
  expect(s.boxMessageOf(k)).toBe("Item 36: 12a is not an amount. The box was left blank.");
  s.dispose();
}, 120_000);

test("a box the official page takes centavos in keeps taking them (2551Q item 15)", async () => {
  const s = await opened(at("2551Q", 2024, 1));
  expect(entryOf(s.schema, "frm2551Qv2018:txt15")).toEqual({ whole: false, entry: undefined });
  s.dispose();
}, 120_000);

test("a box the official page rounds when left takes the point, on the forms that have one", async () => {
  for (const [target, key, entry] of [
    [at("1702Q", 2024, 1), "frm1702q:Sched1:txtTax1A", "round"],
    [at("1701MS", 2024, 1), "frm1701MS:txtGrossa", "round"],
    [at("1702MX", 2024, 1), "frm1702MX:txtPg2Sc2Itm1A", "round"],
    [at("1702MX", 2024, 1), "frm1702MX:txtPg4Sc10Itm1A", "cut"],
    // Its official box has no filter and no rounding, and the return holds whole pesos: the host refuses a fraction.
    [at("1702RT", 2024, 1), "frm1702RT:txtPg2Pt4I27Sales", undefined],
  ] as const) {
    const s = await opened(target);
    expect(entryOf(s.schema, key)).toEqual({ whole: true, entry });
    s.dispose();
  }
}, 240_000);

test("1701A item 36 takes no minus and 1701Q item 42A does; a negative saved in item 36 loads and shows as it is", async () => {
  const flag = (schema: FormSchema | null | undefined, key: string) =>
    (schema?.parts ?? []).flatMap((p) => p.items).flatMap((i) => i.f ?? []).find((f) => f.k === key)?.n;
  const q = await opened(at("1701Q", 2025, 1));
  expect(!!flag(q.schema, "frm1701q:txt42A")).toBe(false);
  expect(!!flag(q.schema, "frm1701q:txt36A")).toBe(true);
  q.dispose();
  const s = await opened(at("1701A", 2024, 1));
  const k = "frm1701A:txt36A";
  expect(!!flag(s.schema, k)).toBe(true);
  s.choose({ "frm1701A:optTaxType_1": "true" });
  s.choose({ "frm1701A:optATC_1": "true" });
  await s.idle();
  s.edit(k, "-5000");
  s.flush();
  await s.idle();
  s.blur(k);
  await s.idle();
  expect(s.shownOf(k)).toBe("-5,000.00");
  s.dispose();
}, 120_000);
