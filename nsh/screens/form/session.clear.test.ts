// F7-1: emptying a number box (an amount, a percent, a whole number), through the real door (scratch database, the demo taxpayer).
// Select-all and Backspace, Cut: the kit's MoneyInput reports "". The host refuses a blank amount or whole number
// ("must be an amount such as 1234.50 (got ``)") where it holds no blank, and the page used to put the draft's OLD number back
// in the box 250 ms later and call it saved. The old page (the old shell's form_page.js edit() and flush()) staged the "" too, the host
// refused it, syncChanged left the typed (blank) text in the box and the draft kept the old amount: the box and the draft
// disagreed and a save wrote the old number. Now a refused blank is staged as the host's cleared value, zero.
// Tests in this file share one database, in order; each uses its own form or period.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { onePeriods } from "./schema";
import { FormSession, type FormTarget, type SessionHooks } from "./session";

// The first form call of a process builds every form's schema (the host does it lazily, once per process); a test's JS call has 2 s on the
// headless runner, a file's load 10 s.
warmForms();

const at = (formCode: string, year: number, period: number): FormTarget => ({ tin: DEMO.tin, formCode, year, period, mode: "return" });

function hooks(): SessionHooks & { toasts: string[]; undo: () => void } {
  const toasts: string[] = [];
  const h = {
    toasts,
    undo: () => {},
    toast: ((message, options) => {
      toasts.push(message);
      if (options?.action?.label === "Undo") h.undo = options.action.onPress;
      return "t" + toasts.length;
    }) as SessionHooks["toast"],
  };
  return h;
}

async function opened(target: FormTarget, h?: SessionHooks): Promise<FormSession> {
  createDemoTaxpayer();
  const s = new FormSession(target, h);
  expect(await s.open()).toBe(null);
  await s.idle();
  return s;
}

test("F7-1: 1601C, an emptied amount box holds zero: the draft, the box and the save line agree; then 250 is 250", async () => {
  const h = hooks();
  const K = "frm1601c:txtTax15";
  const s = await opened(at("1601C", 2025, 3), h);
  s.edit(K, "1000");
  await s.idle();
  expect(s.valueOf(K)).toBe("1,000.00");
  expect(s.saveState().state).toBe("saved");
  // Select-all and Backspace: the box is empty at once, and the save line says there is something to save.
  s.edit(K, "");
  expect(s.box(K).value()).toBe("");
  expect(s.saveState().state).toBe("unsaved");
  await s.idle();
  expect(s.valueOf(K)).toBe("0.00");
  expect(s.box(K).value()).toBe("0.00");
  expect(s.messageOf(s.itemIdForKey(K)!)).not.toContain("must be an amount");
  expect(s.saveState().state).toBe("saved");
  expect(h.toasts).toEqual([]);
  // What is stored is zero too: a new page on the same return reads it back.
  s.dispose();
  const again = await opened(at("1601C", 2025, 3));
  expect(again.valueOf(K)).toBe("0.00");
  expect(again.box(K).value()).toBe("0.00");
  // The box took the keys with its zero selected: the filer types 250 over it.
  again.edit(K, "250");
  expect(again.box(K).value()).toBe("250");
  await again.idle();
  expect(again.valueOf(K)).toBe("250.00");
  expect(again.saveState().state).toBe("saved");
  again.dispose();
});

test("F7-1: 2551Q, the same, and what the box computes follows the zero", async () => {
  const K = "txtATCAmt1";
  const s = await opened(at("2551Q", 2025, 2));
  s.edit(K, "10000");
  await s.idle();
  expect(s.valueOf("txtATCDue1")).toBe("300.00");
  s.edit(K, "");
  await s.idle();
  expect(s.valueOf(K)).toBe("0.00");
  expect(s.box(K).value()).toBe("0.00");
  expect(s.valueOf("txtATCDue1")).toBe("0.00");
  expect(s.box("txtATCDue1").value()).toBe("0.00");
  expect(s.saveState().state).toBe("saved");
  s.edit(K, "250");
  await s.idle();
  expect(s.valueOf(K)).toBe("250.00");
  expect(s.box(K).value()).toBe("250");
  s.dispose();
});

test("F7-1: emptied and left at once (Backspace, then Tab before the flush): the zero shows once it is held", async () => {
  const K = "frm2551Qv2018:txt15";
  const s = await opened(at("2551Q", 2024, 2));
  s.edit(K, "75.5");
  s.blur(K);
  await s.idle();
  expect(s.valueOf(K)).toBe("75.50");
  s.edit(K, "");
  s.blur(K);
  await s.idle();
  expect(s.valueOf(K)).toBe("0.00");
  expect(s.box(K).value()).toBe("0.00");
  expect(s.saveState().state).toBe("saved");
  s.dispose();
});

test("F7-1: a whole-number box (1601C sheets attached) holds zero when emptied, then takes the next digit", async () => {
  const K = "frm1601c:txtSheets";
  const s = await opened(at("1601C", 2024, 5));
  s.edit(K, "3");
  await s.idle();
  expect(s.valueOf(K)).toBe("3");
  s.edit(K, "");
  expect(s.box(K).value()).toBe("");
  await s.idle();
  expect(s.valueOf(K)).toBe("0");
  expect(s.box(K).value()).toBe("0");
  expect(s.saveState().state).toBe("saved");
  s.edit(K, "7");
  await s.idle();
  expect(s.valueOf(K)).toBe("7");
  expect(s.box(K).value()).toBe("7");
  s.dispose();
});

test("F7-1: a percent box (1600PT schedule 1's tax rate) holds zero when emptied, then takes the next digits", async () => {
  const K = "frm1600PT:Pg2Sc1TaxRate1";
  const s = await opened(at("1600PT", 2025, 3));
  s.edit(K, "12.5");
  await s.idle();
  expect(s.valueOf(K)).toBe("12.50");
  s.edit(K, "");
  expect(s.box(K).value()).toBe("");
  await s.idle();
  expect(s.valueOf(K)).toBe("0.00");
  expect(s.box(K).value()).toBe("0.00");
  expect(s.saveState().state).toBe("saved");
  s.edit(K, "3");
  await s.idle();
  expect(s.valueOf(K)).toBe("3.00");
  expect(s.box(K).value()).toBe("3");
  s.dispose();
});

test("F7-1: a box the host holds blank stays blank: nothing is staged as zero", async () => {
  // 1701Q's birth year is a whole-number box the host holds blank (it is not a count the form sums).
  const K = "frm1701q:txtBirthYear";
  const s = await opened(at("1701Q", 2025, 2));
  s.edit(K, "1990");
  await s.idle();
  expect(s.valueOf(K)).toBe("1990");
  s.edit(K, "");
  await s.idle();
  expect(s.valueOf(K)).toBe("");
  expect(s.box(K).value()).toBe("");
  s.dispose();
});

// 2000 Schedule 1, a row whose tax due the form works out and the filer may type over (DS103, DS109).
const row2000 = (n: number) => ({ atc: "drpATCCode" + n, base: "frm2000:sched1:txtTaxBase" + n, due: "frm2000:sched1:txtTaxDue" + n });
const atc2000 = (s: FormSession, n: number, code: string) => ({ [row2000(n).atc]: s.box(row2000(n).atc).options().find((o) => o.label.startsWith(code))!.value });
const TYPED_OVER = "You typed this amount. Clear it and the form works the tax out again.";

const SAMPLE_2000: FormTarget = { tin: DEMO.tin, formCode: "2000", year: 0, period: 0, mode: "sample" };

/** A 2000 sample whose first row is DS103 on 5,000 with 37.50 typed over its tax due; its month is not set yet. */
async function sample2000(h?: SessionHooks): Promise<FormSession> {
  const s = await opened(SAMPLE_2000, h);
  s.choose(atc2000(s, 0, "DS103"));
  s.edit(row2000(0).base, "5000");
  await s.idle();
  s.edit(row2000(0).due, "37.50");
  await s.idle();
  expect(s.valueOf(row2000(0).due)).toBe("37.50");
  return s;
}

async function setMonth2000(s: FormSession, text: string) {
  const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.month.k === "frm2000:txtMonth")!;
  s.edit(period.periodKey, text);
  await s.idle();
}

test("2000: an amount typed over the form's own gives way to it when the box is emptied, and no note names another amount", async () => {
  const { base, due } = row2000(0);
  const s = await opened(at("2000", 2025, 3));
  expect(s.box(due).locked()).toBe(true);
  expect(s.box(due).note?.()).toBe("");
  s.choose(atc2000(s, 0, "DS103"));
  s.edit(base, "5000");
  await s.idle();
  expect([s.valueOf(due), s.box(due).value()]).toEqual(["3,750.00", "3,750.00"]);
  expect(s.box(due).locked()).toBe(false);
  expect(s.box(due).note?.()).toContain("BIR's program takes 75% of the tax base.");
  s.edit(due, "37.50");
  await s.idle();
  expect(s.valueOf(due)).toBe("37.50");
  expect(s.valueOf("frm2000:txtTax14")).toBe("37.50");
  expect(s.box(due).note?.()).toBe(TYPED_OVER);
  s.edit(due, "");
  await s.idle();
  expect([s.valueOf(due), s.box(due).value()]).toEqual(["3,750.00", "3,750.00"]);
  expect(s.boxNoteOf(due)).toBe("");
  expect(s.boxMessageOf(due)).toBe("");
  expect(s.box(due).note?.()).toContain("BIR's program takes 75% of the tax base.");
  // No tax due at all: the line names the amount that brings the form's own back, for the box draws a zero as empty.
  s.edit(due, "0");
  await s.idle();
  expect(s.valueOf("frm2000:txtTax14")).toBe("0.00");
  expect(s.box(due).note?.()).toBe("You typed 0. To use the form's own tax again, type 3,750.00.");
  s.edit(due, "3750");
  await s.idle();
  expect(s.valueOf("frm2000:txtTax14")).toBe("3,750.00");
  expect(s.box(due).note?.()).toContain("BIR's program takes 75% of the tax base.");
  expect(s.saveState().state).toBe("saved");
  s.dispose();
});

test("2000 sample: once its period is set, an amount typed over the form's own is still there and open, one that gave way is not", async () => {
  const [first, second] = [row2000(0), row2000(1)];
  const s = await sample2000();
  s.choose(atc2000(s, 1, "DS109"));
  s.edit(second.base, "300000");
  await s.idle();
  s.edit(second.due, "5.50");
  await s.idle();
  expect([s.valueOf(first.due), s.valueOf(second.due)]).toEqual(["37.50", "5.50"]);
  s.edit(second.base, "500000");
  await s.idle();
  expect(s.valueOf(second.due)).toBe("50.00");

  await setMonth2000(s, "04/2025");
  expect([s.valueOf(first.due), s.valueOf(second.due)]).toEqual(["37.50", "50.00"]);
  expect([s.box(first.due).locked(), s.box(second.due).locked()]).toEqual([false, false]);
  expect(s.box(first.due).note?.()).toBe(TYPED_OVER);
  s.dispose();
});

test("2000 sample: once its period is set, the first row is as the page showed it: another ATC, deleted, or brought back", async () => {
  const { atc, base, due } = row2000(0);
  const total = "frm2000:txtTax14";
  const row = (s: FormSession) => [atc, base, due, total].map((k) => s.valueOf(k));

  const other = await sample2000();
  other.choose(atc2000(other, 0, "DS010"));
  await other.idle();
  const shown = row(other);
  expect(shown.slice(1)).toEqual(["5,000.00", "0.00", "0.00"]);
  await setMonth2000(other, "05/2025");
  expect(row(other)).toEqual(shown);
  other.dispose();

  // A return nothing was typed in, for the same month.
  const fresh = await opened(SAMPLE_2000);
  await setMonth2000(fresh, "06/2025");
  const none = row(fresh);
  fresh.dispose();
  const drawer = [atc, base, "frm2000:sched1:txtTaxRate0", due];
  const deleted = await sample2000();
  deleted.deleteRow(drawer);
  await deleted.idle();
  await setMonth2000(deleted, "06/2025");
  expect(row(deleted)).toEqual(none);
  expect(deleted.valueOf(total)).toBe("0.00");
  deleted.dispose();

  const h = hooks();
  const back = await sample2000(h);
  const before = row(back);
  back.deleteRow(drawer);
  await back.idle();
  expect(back.valueOf(total)).toBe("0.00");
  h.undo();
  await back.idle();
  await setMonth2000(back, "07/2025");
  expect(row(back)).toEqual(before);
  expect(back.box(due).note?.()).toBe(TYPED_OVER);
  back.dispose();
});

test("B19/F7-1: a box the host refuses keeps what was typed, with the reason on the box", async () => {
  const K = "txtATCAmt1";
  const s = await opened(at("2551Q", 2023, 2));
  s.edit(K, "12");
  await s.idle();
  expect(s.valueOf(K)).toBe("12.00");
  s.edit(K, "abc");
  await s.idle();
  expect(s.box(K).value()).toBe("abc");
  expect(s.boxMessageOf(K)).toContain("type an amount");
  s.dispose();
});

test("an agent's fill that dropped a choice: the page drops it from its own draft, and its save does not store it again", async () => {
  const METHOD = "frm1701q:optMethodOfDeduction";
  const target = at("1701Q", 2025, 3);
  const s = await opened(target);
  s.choose({ "frm1701q:optType_1": "true", "frm1701q:optATC_1": "true", [METHOD + ":_2"]: "true" });
  await s.idle();
  s.saveNow();
  await s.idle();
  expect(s.valueOf(METHOD + ":_2")).toBe("true");
  // The agent's `choose`: one edit, and the answer its fill left unanswered.
  s.choose({ "frm1701q:txtSheets": "3" }, [METHOD]);
  await s.idle();
  expect(s.valueOf(METHOD + ":_2")).toBe("false");
  s.saveNow();
  await s.idle();
  s.dispose();
  const again = await opened(target);
  expect(again.valueOf("frm1701q:txtSheets")).toBe("3");
  expect(again.valueOf(METHOD + ":_1")).toBe("false");
  expect(again.valueOf(METHOD + ":_2")).toBe("false");
  // A clear alone is saved too.
  again.choose({ [METHOD + ":_2"]: "true" });
  await again.idle();
  again.choose({}, [METHOD]);
  await again.idle();
  again.saveNow();
  await again.idle();
  again.dispose();
  const last = await opened(target);
  expect(last.valueOf(METHOD + ":_2")).toBe("false");
  last.dispose();
});

test("an agent's fill that dropped the ATC and the rate beside a pick of Estate: one fill, and the graduated income stays", async () => {
  const INCOME = "frm1701q:txt36A";
  const target = at("1701Q", 2025, 1);
  const s = await opened(target);
  s.choose({ "frm1701q:optType_2": "true", "frm1701q:optATC_1": "true", "frm1701q:optTaxRate_1": "true", "frm1701q:optMethodOfDeduction:_2": "true" });
  await s.idle();
  s.edit(INCOME, "250000");
  await s.idle();
  s.saveNow();
  await s.idle();
  expect(s.valueOf(INCOME)).toBe("250,000.00");
  // Estate brings the graduated rate back; dropped in a fill of their own, the ATC and the rate would zero the income first.
  s.choose({ "frm1701q:optType_3": "true" }, ["frm1701q:optATC", "frm1701q:optTaxRate"]);
  await s.idle();
  expect(s.valueOf("frm1701q:optType_3")).toBe("true");
  expect(s.valueOf(INCOME)).toBe("250,000.00");
  s.saveNow();
  await s.idle();
  s.dispose();
  const again = await opened(target);
  expect(again.valueOf("frm1701q:optType_3")).toBe("true");
  expect(again.valueOf(INCOME)).toBe("250,000.00");
  again.dispose();
});

test("an agent's fill that dropped the ATC and the rate alone asks first: Cancel, or leaving with the question open, keeps the income", async () => {
  const INCOME = "frm1701q:txt36A";
  const DROPPED = ["frm1701q:optATC", "frm1701q:optTaxRate"];
  const target = at("1701Q", 2025, 2);
  const s = await opened(target);
  s.choose({ "frm1701q:optType_2": "true", "frm1701q:optATC_1": "true", "frm1701q:optTaxRate_1": "true", "frm1701q:optMethodOfDeduction:_2": "true" });
  await s.idle();
  s.edit(INCOME, "250000");
  await s.idle();
  s.saveNow();
  await s.idle();
  // The removal goes through the page's normal question, and nothing is stored while it is open.
  s.choose({}, DROPPED);
  expect(s.overlay()?.kind).toBe("removal");
  expect(s.valueOf(INCOME)).toBe("250,000.00");
  s.dispose();
  const left = await opened(target);
  expect(left.valueOf(INCOME)).toBe("250,000.00");
  expect(left.valueOf("frm1701q:optATC_1")).toBe("true");
  left.choose({}, DROPPED);
  expect(left.overlay()?.kind).toBe("removal");
  left.cancelRemoval();
  await left.idle();
  expect(left.valueOf(INCOME)).toBe("250,000.00");
  // Cancel dropped the question with its answers: a later edit does not drop them after all.
  left.choose({ "frm1701q:txtSheets": "2" });
  await left.idle();
  expect(left.overlay()).toBe(null);
  expect(left.valueOf("frm1701q:optATC_1")).toBe("true");
  left.choose({}, DROPPED);
  left.confirmRemoval();
  await left.idle();
  expect(left.valueOf("frm1701q:optATC_1")).not.toBe("true");
  left.dispose();
});

const EXEMPT_SALES = "frm2550qv2024:exemptSales";
const INPUT_TAX_DIRECT = "frm2550qv2024:sched2InputTaxDirect";
const INPUT_TAX_SHARED = "frm2550qv2024:sched2AmountInputTax";
/** Longer than the pause in typing that writes a box. */
const longPause = () => new Promise((done) => setTimeout(done, 600));

test("2550Q Item 33: blank for the next amount it keeps the input taxes of Schedule 2, left blank they go with it, said once", async () => {
  const s = await opened(at("2550Q", 2025, 1));
  const schedule2 = s.row(s.itemIdForKey(INPUT_TAX_SHARED)!);
  expect(s.box(INPUT_TAX_SHARED).locked()).toBe(true);
  expect(schedule2().notes).toEqual(["Opens with an amount in Item 33, Exempt Sales."]);
  s.focus(EXEMPT_SALES);
  s.edit(EXEMPT_SALES, "8888");
  await s.idle();
  expect(s.box(INPUT_TAX_SHARED).locked()).toBe(false);
  s.edit(INPUT_TAX_SHARED, "1111");
  await s.idle();
  s.edit(EXEMPT_SALES, "");
  await longPause();
  expect(s.valueOf(EXEMPT_SALES)).toBe("8,888.00");
  expect(s.valueOf(INPUT_TAX_SHARED)).toBe("1,111.00");
  s.edit(EXEMPT_SALES, "9000");
  await s.idle();
  expect(s.valueOf(EXEMPT_SALES)).toBe("9,000.00");
  expect(s.valueOf(INPUT_TAX_SHARED)).toBe("1,111.00");
  s.edit(EXEMPT_SALES, "");
  s.blur(EXEMPT_SALES);
  await s.idle();
  expect(s.valueOf(EXEMPT_SALES)).toBe("0.00");
  expect(s.box(INPUT_TAX_SHARED).value()).toBe("0.00");
  expect(s.box(INPUT_TAX_SHARED).locked()).toBe(true);
  expect(schedule2().notes).toEqual(["The input tax typed in Schedule 2 was cleared: Item 33, Exempt Sales, has no amount."]);
  s.edit("frm2550qv2024:vatableSales", "100000");
  await s.idle();
  expect(schedule2().notes).toEqual(["Opens with an amount in Item 33, Exempt Sales."]);
  s.dispose();
});

test("2550Q Item 33: with nothing typed in Schedule 2 its blank is written like any other", async () => {
  const s = await opened(at("2550Q", 2025, 2));
  s.focus(EXEMPT_SALES);
  s.edit(EXEMPT_SALES, "8888");
  await s.idle();
  s.edit(EXEMPT_SALES, "");
  await s.idle();
  expect(s.valueOf(EXEMPT_SALES)).toBe("0.00");
  s.dispose();
});

test("2550Q Schedule 2: an input tax stored without Item 33 can be typed over, and its box shuts once it is left blank", async () => {
  const target = at("2550Q", 2025, 3);
  const first = await opened(target);
  await first.flushNow();
  first.dispose();
  const draft = bir.get_form_draft(DEMO.tin, "2550Q", 2025, 3) as { status: string; schedule_2: Record<string, number> };
  const schedule_2 = { ...draft.schedule_2, input_tax_not_directly_attributable: 1111 };
  bir.save_form_draft(DEMO.tin, "2550Q", 2025, 3, draft.status, { ...draft, schedule_2 });
  const s = await opened(target);
  expect(s.valueOf(INPUT_TAX_SHARED)).toBe("1,111.00");
  expect(s.box(INPUT_TAX_SHARED).locked()).toBe(false);
  expect(s.box(INPUT_TAX_DIRECT).locked()).toBe(false);
  s.focus(INPUT_TAX_SHARED);
  s.edit(INPUT_TAX_SHARED, "");
  await longPause();
  expect(s.box(INPUT_TAX_SHARED).locked()).toBe(false);
  s.edit(INPUT_TAX_SHARED, "999");
  await s.idle();
  expect(s.valueOf(INPUT_TAX_SHARED)).toBe("999.00");
  s.edit(INPUT_TAX_SHARED, "");
  s.blur(INPUT_TAX_SHARED);
  await s.idle();
  expect(s.valueOf(INPUT_TAX_SHARED)).toBe("0.00");
  expect(s.box(INPUT_TAX_SHARED).locked()).toBe(true);
  expect(s.box(INPUT_TAX_DIRECT).locked()).toBe(true);
  s.dispose();
});
