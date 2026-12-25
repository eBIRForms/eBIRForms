// A Form library sample whose period is set last: the return is made again from the typing, and it is the one the page showed, not one
// that brings back what an answer cleared or a deleted row held.
import { expect, test } from "nsh/test";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { onePeriods } from "./schema";
import { FormSession } from "./session";

// The first form call of a process builds every form's schema; a test's JS call has 2 s on the headless runner, a file's load 10 s.
warmForms();

type Toast = { message: string; action?: { label: string; onPress: () => void } };

const K = (n: string) => "frm1601EQ:" + n;
const rowKeys = (n: number) => [K("txtAtcCd" + n), K("txtTaxBase" + n), K("txtTaxRate" + n), K("txtTaxbeWithHeld" + n)];

async function sample(formCode: string, toasts: Toast[] = []): Promise<FormSession> {
  createDemoTaxpayer();
  const s = new FormSession({ tin: DEMO.tin, formCode, year: 0, period: 0, mode: "sample" }, { toast: (message, o) => toasts.push({ message, action: o?.action }) });
  expect(await s.open()).toBe(null);
  await s.idle();
  return s;
}

/** A 1601EQ sample with WI100 on 1,000 typed first and WI010 on 2,000 after it: the form lists WI010 above. */
async function twoAtcs(toasts?: Toast[]): Promise<FormSession> {
  const s = await sample("1601EQ", toasts);
  s.choose({ [K("optWithheld:Y")]: "true", [K("optCategory:P")]: "true" });
  s.choose({ [K("txtAtcCd1")]: "WI100" });
  s.edit(K("txtTaxBase1"), "1000");
  s.flush();
  s.choose({ [K("txtAtcCd2")]: "WI010" });
  s.edit(K("txtTaxBase1"), "2000");
  s.flush();
  await s.idle();
  expect(rowsOf(s)).toEqual(["WI010", "2,000.00", "WI100", "1,000.00"]);
  return s;
}

const rowsOf = (s: FormSession) => [1, 2].flatMap((n) => rowKeys(n).slice(0, 2).map((k) => s.valueOf(k)));

async function setQuarter(s: FormSession, year: string) {
  s.edit(K("txtYear"), year);
  s.choose({ [K("optQuarter:3")]: "true" });
  await s.idle();
  expect([s.valueOf(K("txtYear")), s.valueOf(K("optQuarter:3"))]).toEqual([year, "true"]);
}

test("Sample: rows the form lists in its own order keep their amounts when the period is set", async () => {
  const s = await twoAtcs();
  await setQuarter(s, "2021");
  expect(rowsOf(s)).toEqual(["WI010", "2,000.00", "WI100", "1,000.00"]);
  s.dispose();
});

test("Sample: a deleted row stays deleted when the period is set, and one brought back stays", async () => {
  const s = await twoAtcs();
  s.deleteRow(rowKeys(1));
  await s.idle();
  await setQuarter(s, "2022");
  expect(rowsOf(s)).toEqual(["WI100", "1,000.00", "", ""]);
  s.dispose();

  const toasts: Toast[] = [];
  const back = await twoAtcs(toasts);
  back.deleteRow(rowKeys(1));
  await back.idle();
  toasts.find((t) => t.action?.label === "Undo")!.action!.onPress();
  await back.idle();
  await setQuarter(back, "2023");
  expect(rowsOf(back)).toEqual(["WI010", "2,000.00", "WI100", "1,000.00"]);
  back.dispose();
});

test("Sample: what item 4 No cleared on 1601EQ stays cleared when the period is set", async () => {
  const s = await twoAtcs();
  s.edit(K("txtTax20"), "5000");
  await s.idle();
  s.choose({ [K("optWithheld:N")]: "true", [K("optWithheld:Y")]: "false" });
  const overlay = s.overlay();
  expect(overlay?.kind === "removal" ? overlay.message : "").toContain("clears items 20 to 23 and the penalties");
  s.confirmRemoval();
  await s.idle();
  const cleared = () => ["txtAtcCd1", "txtTax20", "txtTax30", "optWithheld:N"].map((n) => s.valueOf(K(n)));
  expect(cleared()).toEqual(["", "0.00", "0.00", "true"]);
  await setQuarter(s, "2024");
  expect(cleared()).toEqual(["", "0.00", "0.00", "true"]);
  s.dispose();
});

test("Sample: 2550M Schedule 5's amounts are kept when the month is set, and those that went with item 15 stay away", async () => {
  const [direct, shared, sales] = ["txtinputtaxSched5", "txtAmountInputnotDirectSched5", "frm2550m:txtTax15"];
  const s = await sample("2550M");
  const type = async (k: string, text: string) => {
    s.edit(k, text);
    await s.idle();
  };
  const amounts = () => [direct, shared, "frm2550m:txtTax20C"].map((k) => s.valueOf(k));
  const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.month.k === "frm2550m:RtnYear")!;
  await type(sales, "5000");
  await type(direct, "100");
  await type(shared, "300");
  await type(period.periodKey, "06/2022");
  expect(amounts()).toEqual(["100.00", "300.00", "400.00"]);
  await type(sales, "");
  expect(amounts()).toEqual(["0.00", "0.00", "0.00"]);
  await type(sales, "7000");
  await type(period.periodKey, "07/2022");
  expect(s.valueOf(sales)).toBe("7,000.00");
  expect(amounts()).toEqual(["0.00", "0.00", "0.00"]);
  s.dispose();
});
