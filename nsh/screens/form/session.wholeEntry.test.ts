// Whole-number entry: where the official page's key filter takes digits only (wholenumber), the box is drawn whole: it
// shows no centavos, and a value saved with centavos loads and stays as it was saved. Where the official filter takes a
// decimal point, the box keeps taking centavos.
import { expect, test } from "nsh/test";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import type { FormSchema } from "./contract";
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

/** The box's whole flag, a field's or its schedule column's. */
function wholeOf(schema: FormSchema | null | undefined, key: string): boolean | undefined {
  for (const part of schema?.parts ?? []) {
    for (const item of part.items) {
      const field = (item.f ?? []).find((f) => f.k === key);
      if (field) return !!field.w;
      for (const row of item.keys ?? []) {
        const c = row.indexOf(key);
        if (c >= 0) return !!item.cols?.[c]?.w;
      }
    }
  }
  return undefined;
}

test("1701A item 36: a whole-peso box; centavos saved in it load and stay as saved", async () => {
  const s = await opened(at("1701A", 2024, 1));
  const k = "frm1701A:txt36A";
  expect(wholeOf(s.schema, k)).toBe(true);
  // Part IV.A opens once the graduated rates and an ATC are picked.
  s.choose({ "frm1701A:optTaxType_1": "true" });
  s.choose({ "frm1701A:optATC_1": "true" });
  await s.idle();
  s.edit(k, "5000");
  s.flush();
  await s.idle();
  s.blur(k);
  await s.idle();
  expect(s.shownOf(k)).toBe("5,000");
  // A value with centavos (saved before the box took whole pesos only) is not rounded or refused.
  s.edit(k, "1234567.89");
  s.flush();
  await s.idle();
  s.blur(k);
  await s.idle();
  expect(s.shownOf(k)).toBe("1234567.89");
  expect(JSON.stringify(s.draft())).toContain("1234567.89");
  s.dispose();
}, 120_000);

test("a box the official page takes centavos in keeps taking them (2551Q item 15)", async () => {
  const s = await opened(at("2551Q", 2024, 1));
  expect(wholeOf(s.schema, "frm2551Qv2018:txt15")).toBe(false);
  s.dispose();
}, 120_000);
