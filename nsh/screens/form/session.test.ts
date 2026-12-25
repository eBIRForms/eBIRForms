// The form session through the real door, against an empty scratch database and the demo taxpayer (Juana Santos).
// Tests in this file share one database, in order.
import { expect, test } from "nsh/test";
import { bir, type ReceiptQuestion, type ScreenFormExisting } from "../../bir";
import { DEMO, createDemoTaxpayer, warmForms } from "../../bir/testing";
import { todoRows, type TodoPart } from "../../lib/todo";
import type { FormSchema, SchemaItem } from "./contract";
import { controlGroups, dateRanges, existingOfferFor, onePeriods, splitOptionKey } from "./schema";
import { focusPreviewTarget, resolvePreviewCell, storedPreviewKey } from "../print/focusBridge";
import { Print } from "../print/native";
import { FormSession, bindError, sentStatusLine, type FormTarget } from "./session";

// The first form call of a process builds every form's schema; a test's JS call has 2 s on the headless runner, a file's load 10 s.
warmForms();

const Q1: FormTarget = { tin: DEMO.tin, formCode: "2551Q", year: 2025, period: 1, mode: "return" };

async function opened(target: FormTarget = Q1): Promise<FormSession> {
  createDemoTaxpayer();
  const s = new FormSession(target);
  expect(await s.open()).toBe(null);
  await s.idle();
  return s;
}


test("the immutable header names a confirmation from the Buwiz account and warns when its BIR time is missing", () => {
  const confirmation = {
    id: "conf-1", tin: "12345678800000", file_name: null, form_type: null, period: null, bir_received_at: null, received_at: 1,
    stored_at: 1, size_bytes: 1, sent_through_share: false, match_state: "matched" as const, receipt_id: 1, raw_fetched: false,
  };
  const sentAt = "2026-10-09T13:04:00Z";
  const confirmedAt = "2026-10-09T13:10:00Z";
  const line = sentStatusLine(sentAt, false, false, false, confirmedAt, confirmation);
  expect(line).toContain("Confirmed by the BIR through your Buwiz account. Nothing here can be changed.");
  expect(line).not.toContain("confirmed Oct");
  expect(sentStatusLine(sentAt, false, false, false, null, { ...confirmation, match_state: "missing_time" })).toContain(
    "The BIR's filing time could not be read from this confirmation.",
  );
  expect(sentStatusLine(sentAt, false, false, false, confirmedAt, null)).toContain("confirmed Oct");
  const missingTimeLink = sentStatusLine(sentAt, false, false, false, confirmedAt, {
    ...confirmation,
    match_state: "missing_time",
  });
  expect(missingTimeLink).toContain("confirmed Oct");
  expect(missingTimeLink).not.toContain("through your Buwiz account");
  expect(sentStatusLine(sentAt, false, false, true, null, null)).toContain(
    "The BIR's confirmation for this return goes to the TIN owner's Buwiz account.",
  );
});

test("a 2551Q opens: its schema, the profile's locked boxes, a fresh Draft not saved yet", async () => {
  const s = await opened();
  expect(s.fieldCount()).toBe(85); // PR 3: the Year Ended month+year is one period field
  expect(s.status()).toBe("Draft");
  expect(s.header().editable).toBe(true);
  expect(s.valueOf("frm2551Qv2018:txtTIN1")).toBe("000");
  expect(s.box("frm2551Qv2018:txtTIN1").locked()).toBe(true);
  expect(s.box("txtATCAmt1").locked()).toBe(false);
  // A computed amount shows 0.00 and is shut.
  expect(s.box("txtATCDue1").locked()).toBe(true);
  expect(s.saveState().state).toBe("idle");
  s.dispose();
});

test("typing stages; 300 ms later the fill computes the tax and the amount reformats on blur", async () => {
  const s = await opened();
  s.edit("txtATCAmt1", "10000");
  // Typing shows at once and the draft has not taken it yet.
  expect(s.box("txtATCAmt1").value()).toBe("10000");
  expect(s.valueOf("txtATCDue1")).not.toBe("300.00");
  await s.idle();
  expect(s.valueOf("txtATCDue1")).toBe("300.00");
  expect(s.box("txtATCDue1").value()).toBe("300.00");
  expect(s.box("frm2551Qv2018:txt14").value()).toBe("300.00");
  // The box the user typed keeps the typing until they leave it.
  expect(s.box("txtATCAmt1").value()).toBe("10000");
  s.blur("txtATCAmt1");
  expect(s.box("txtATCAmt1").value()).toBe("10,000.00");
  await s.idle();
  s.dispose();
});

test("autosave: a successful fill saves after the quiet; reopening reads the amount back", async () => {
  const s = await opened();
  s.edit("txtATCAmt2", "2000");
  await s.idle();
  expect(s.saveState().state).toBe("saved");
  expect(s.isSaved()).toBe(true);
  expect(s.isDirty()).toBe(false);
  s.dispose();
  const again = await opened();
  expect(again.valueOf("txtATCAmt1")).toBe("10,000.00");
  expect(again.valueOf("txtATCAmt2")).toBe("2,000.00");
  expect(again.saveState().state).toBe("saved");
  again.dispose();
});

test("leaving the page within the quiet still saves what was typed", async () => {
  const s = await opened();
  s.edit("txtATCAmt3", "500");
  s.dispose();
  const again = await opened();
  expect(again.valueOf("txtATCAmt3")).toBe("500.00");
  again.dispose();
});

test("2551Q: a refused calendar Year Ended month stays visible while ATC edits autosave", async () => {
  // Q3: the touched-only test below needs Q4 never saved.
  const target = { ...Q1, period: 3 };
  const s = await opened(target);
  const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.month.k === "frm2551Qv2018:rtnMonth")!;
  const calendarMonthRefusal = () => s.boxMessageOf(period.month.k);
  s.pickRadio("frm2551Qv2018:forThe_1");
  await s.idle();
  s.edit(period.periodKey, "06/2025");
  await s.idle();
  expect(calendarMonthRefusal()).toContain("December");

  s.edit("txtATCAmt2", "2500");
  await s.idle();
  expect(calendarMonthRefusal()).toContain("December");
  const again = await opened(target);
  const savedAmount = again.valueOf("txtATCAmt2");
  again.dispose();
  s.dispose();
  expect(savedAmount).toBe("2,500.00");
});

test("validation messages bind to their items: by key, then item number, then TIN, then label words", async () => {
  const s = await opened();
  // Item 13 (keys name its radios) stays a row message; the EOPT tier names one box, so its
  // sentence lives in the box home and binds to the row through the box's key (B3/B4).
  expect(s.itemIdForKey("frm2551Qv2018:taxRate1")).toBe("1:7");
  expect(s.messageOf("1:7")).toContain("Item 13");
  const eoptKey = Object.keys(s.boxMessages()).find((k) => s.boxMessageOf(k).includes("EOPT tier"));
  expect(eoptKey).toBeTruthy();
  expect(s.itemIdForKey(eoptKey!)).toBe("2:6");
  const items = s.schema!.parts.flatMap((p, pi) => p.items.map((it: SchemaItem, ii) => ({ id: pi + ":" + ii, it })));
  const none = () => undefined;
  expect(bindError({ field: "x", message: "Item 06 is wrong", keys: [] }, items, none)).toBe("1:0");
  expect(bindError({ field: "x", message: "The TIN is not valid", keys: [] }, items, none)).toBe("1:0");
  expect(bindError({ field: "x", message: "Registered Address is too long", keys: [] }, items, none)).toBe("1:3");
  expect(bindError({ field: "x", message: "zzz", keys: [] }, items, none)).toBe("0:0");
  s.dispose();
});

test("a message that cites a page binds on that page, in the part or schedule it names", async () => {
  const on = async (code: string) => {
    const schema = (await bir.screen_form_schema(code)) as FormSchema;
    const items = schema.parts.flatMap((p, pi) => p.items.map((it, ii) => ({ id: `${pi}:${ii}`, it, part: p.n })));
    return (message: string) => {
      const id = bindError({ field: "x", message, keys: [] }, items, () => undefined)!;
      const hit = items.find((x) => x.id === id)!;
      return [hit.part.split(" · ")[0], hit.it.no, hit.it.p];
    };
  };
  const rt = await on("1702RT");
  expect(rt("Item Page 4 Schedule V Item 10 must be equal Item 39 on Page 2 Part IV")).toEqual(["Schedule V", "10", 4]);
  expect(rt("Please provide data on Page 4 Schedule 5 Item 3.")).toEqual(["Schedule V", "3", 4]);
  expect(rt("Page 4 Schedule IIIA Item 5-7 Year Incurred cannot be equal to Page 1 Item 2 Year Ended.")[0]).toBe("Schedule IIIA");
  expect(rt("Please provide a Registered Name on Page 1 Part I Item 8")).toEqual(["Part I", "8", 1]);
  // Page 1 prints no numbered item 9 here: the words find it, never page 3's item 9.
  expect(rt("Please provide a Registered Address on Page 1 Part I Item 9")[2]).toBe(1);
  // The part a 1701 message names, not the first item 11 of the return.
  const i1701 = await on("1701");
  expect(i1701("Page 4 Part IX Item 11 must be equal to Item 23 on Page 2 Part V Schedule 3.A")).toEqual(["Part IX", "11", 4]);
});

test("a message that names a schedule lands in it, on a part that carries both names and on an item written with #", async () => {
  const schema = (await bir.screen_form_schema("1701")) as FormSchema;
  const items = schema.parts.flatMap((p, pi) => p.items.map((it, ii) => ({ id: `${pi}:${ii}`, it, part: p.n })));
  const on = (message: string) => items.find((x) => x.id === bindError({ field: "x", message, keys: [] }, items, () => undefined))!;
  for (const [message, schedule, no] of [
    ["Please complete details in Page 3 Schedule 5 Item #1.", "Schedule 5", "1"],
    ["Please complete details in Page 3 Schedule 5 Item #2.", "Schedule 5", "2"],
    ["Page 3 Part V Schedule 6 Item 3", "Schedule 6", "3"],
  ]) {
    const hit = on(message);
    expect(hit.part).toContain(`· ${schedule} `);
    expect(hit.it.no).toBe(no);
    expect(hit.it.p).toBe(3);
  }
});

test("touched-only errors: a message shows after its row was left, all of them after Check", async () => {
  // A return never saved (Q1 is saved by the tests above, and a stored return's opening messages show at once: F9-1).
  const s = await opened({ ...Q1, period: 4 });
  expect(s.messageOf("1:7")).not.toBe("");
  expect(s.row("1:7")().message).toBe("");
  expect(s.row("2:6")().message).toBe("");
  // Counts never wait for the text (F9-1, the old partErrors): Part I's badge says 1 before anything is left.
  expect(s.part(1)().errors).toBe(1);
  expect(s.box("frm2551Qv2018:taxRate1").invalid()).toBe(false);
  s.focus("frm2551Qv2018:taxRate1");
  s.blur("frm2551Qv2018:taxRate1");
  expect(s.row("1:7")().message).toContain("Item 13");
  expect(s.box("frm2551Qv2018:taxRate1").invalid()).toBe(true);
  expect(s.part(1)().errors).toBe(Object.keys(s.messages()).filter((id) => id === "1:7").length);
  expect(s.row("2:6")().message).toBe("");
  s.check();
  await s.idle();
  // The EOPT tier's sentence sits in the box home; after Check it shows on its box.
  const eoptKey = Object.keys(s.boxMessages()).find((k) => s.boxMessageOf(k).includes("EOPT tier"))!;
  expect(s.itemIdForKey(eoptKey)).toBe("2:6");
  expect(s.box(eoptKey).invalid()).toBe(true);
  const eoptShown = s.box(eoptKey).message?.() || s.row("2:6")().boxMessages.map((b) => b.sentence).join(" ");
  expect(eoptShown).toContain("EOPT tier");
  // A part's badge counts its rows with a message, as the old page's partErrors did (F9-1: two messages on one row are one).
  const items = s.schema!.parts.flatMap((p, pi) => p.items.map((it, ii) => ({ id: `${pi}:${ii}`, it })));
  const rows = new Set(s.errors().map((e) => bindError(e, items, (k) => s.itemIdForKey(k))).filter((id) => id?.startsWith("2:")));
  expect(s.part(2)().errors).toBe(rows.size);
  expect(s.part(2)().errors).toBeGreaterThan(0);
  s.dispose();
});

test("the to-do list (lib/todo): required-empty boxes and messages count at once, shown or not", async () => {
  const s = await opened();
  const parts = s.schema!.parts as unknown as TodoPart[];
  const valuesOf = () => Object.fromEntries(s.schema!.parts.flatMap((p) => p.items.flatMap((it) => (it.f || []).map((f) => [f.k, s.valueOf(f.k)]))));
  // Before anything is left or checked, every row with a host message is already to do (F9-1, the old todo());
  // a box-home sentence counts its row the same way (B3/B4).
  const boxRowsOf = () =>
    Object.fromEntries(
      Object.keys(s.boxMessages())
        .map((k) => s.itemIdForKey(k))
        .filter((id): id is string => id !== undefined && !s.messages()[id])
        .map((id) => [id, " "])
    );
  expect(s.todo().map((r) => r.id)).toEqual(todoRows({ parts, messages: { ...s.messages(), ...boxRowsOf() }, values: valuesOf(), blocked: (k) => s.box(k).locked() }).map((r) => r.id));
  expect(s.todo().length).toBeGreaterThan(0);
  // A sample's period boxes are blank and required: they are to do at once, untouched, before any message shows.
  const sample = await opened({ tin: DEMO.tin, formCode: "2551Q", year: 0, period: 0, mode: "sample" });
  const required = sample.todo().filter((r) => r.reason === "required").map((r) => r.id);
  expect(required.length).toBeGreaterThan(0);
  expect(required.every((id) => id.startsWith("0:"))).toBe(true);
  expect(sample.part(0)().todo).toBe(required.length);
  sample.dispose();
  // Check shows every message: they join the list, strongest reason first, in form order.
  s.check();
  await s.idle();
  const ids = s.todo().map((r) => r.id);
  expect(ids).toEqual(todoRows({ parts, messages: { ...s.messages(), ...boxRowsOf() }, values: Object.fromEntries(s.schema!.parts.flatMap((p) => p.items.flatMap((it) => (it.f || []).map((f) => [f.k, s.valueOf(f.k)])))), blocked: (k) => s.box(k).locked() }).map((r) => r.id));
  expect(ids).toContain("1:7");
  expect(ids).toContain("2:6");
  // The pill's step goes to the first, and the next.
  s.step(1);
  expect(s.stepAt()).toBe(ids[0]);
  expect(s.reveal()!.row).toBe(ids[0]);
  s.step(1);
  expect(s.stepAt()).toBe(ids[1]);
  s.dispose();
});

test("a radio group: a pick ticks one, and the row re-renders alone", async () => {
  const s = await opened();
  const before = { tin: s.row("1:0")(), part2: s.row("2:0")() };
  s.pickRadio("frm2551Qv2018:taxRateNA");
  await s.idle();
  expect(s.valueOf("frm2551Qv2018:taxRateNA")).toBe("true");
  expect(s.radioSelected(["frm2551Qv2018:taxRate1", "frm2551Qv2018:taxRate2", "frm2551Qv2018:taxRateNA"])()).toBe("frm2551Qv2018:taxRateNA");
  expect(s.messageOf("1:7")).not.toContain("Choose the applicable Item 13");
  // Rows the pick did not change keep the very same info object (their signals did not notify).
  expect(s.row("1:0")()).toBe(before.tin);
  expect(s.row("2:0")()).toBe(before.part2);
  s.dispose();
});

test("an answer that removes typed rows asks first; Continue removes them and Undo brings them back", async () => {
  createDemoTaxpayer();
  const t: FormTarget = { tin: DEMO.tin, formCode: "1601EQ", year: 2025, period: 3, mode: "return" };
  const s = await opened(t);
  s.choose({ "frm1601EQ:optWithheld:Y": "true", "frm1601EQ:optCategory:P": "true" });
  s.choose({ "frm1601EQ:txtAtcCd1": "WI010" });
  s.edit("frm1601EQ:txtTaxBase1", "250.5");
  await s.idle();
  expect(s.valueOf("frm1601EQ:txtAtcCd1")).toBe("WI010");
  const toasts: { message: string; action?: { label: string; onPress: () => void } }[] = [];
  const asked = new FormSession(t, { toast: (message, o) => toasts.push({ message, action: o?.action }) });
  await asked.open();
  await asked.idle();
  asked.choose({ "frm1601EQ:txtAtcCd1": "" });
  const overlay = asked.overlay();
  expect(overlay?.kind).toBe("removal");
  expect(overlay?.kind === "removal" ? overlay.message : "").toContain("Clearing this ATC removes its row");
  // Held: the old answer still shows.
  expect(asked.valueOf("frm1601EQ:txtAtcCd1")).toBe("WI010");
  asked.confirmRemoval();
  await asked.idle();
  expect(asked.overlay()).toBe(null);
  expect(asked.valueOf("frm1601EQ:txtAtcCd1")).toBe("");
  const undo = toasts.find((x) => x.action?.label === "Undo");
  expect(undo).toBeTruthy();
  undo!.action!.onPress();
  await asked.idle();
  expect(asked.valueOf("frm1601EQ:txtAtcCd1")).toBe("WI010");
  expect(asked.shownOf("frm1601EQ:txtTaxBase1")).toBe("250.50");
  // Cancel keeps the row.
  asked.choose({ "frm1601EQ:txtAtcCd1": "" });
  expect(asked.overlay()?.kind).toBe("removal");
  asked.cancelRemoval();
  expect(asked.valueOf("frm1601EQ:txtAtcCd1")).toBe("WI010");
  await asked.idle();
  s.dispose();
  asked.dispose();
});

test("1601FQ item 4 No uses the official warning; Cancel restores Yes and nothing clears", async () => {
  createDemoTaxpayer();
  const t: FormTarget = { tin: DEMO.tin, formCode: "1601FQ", year: 2025, period: 3, mode: "return" };
  const s = await opened(t);
  s.choose({ "frm1601FQ:TaxWithheld_1": "true", "frm1601FQ:CatAgent_P": "true" });
  s.choose({ "frm1601FQ:txtAtcCode1": "catalog:0" });
  s.edit("frm1601FQ:txtTaxBase1", "1000");
  await s.idle();

  s.choose({ "frm1601FQ:TaxWithheld_2": "true", "frm1601FQ:TaxWithheld_1": "false" });
  const overlay = s.overlay();
  expect(overlay?.kind).toBe("removal");
  expect(overlay?.kind === "removal" ? overlay.message : "").toBe(
    "You are about to change the value to 'No'. Doing this will clear the entries in Part II and Schedule II.",
  );
  expect(s.valueOf("frm1601FQ:TaxWithheld_1")).toBe("true");
  s.cancelRemoval();
  await s.idle();
  expect(s.valueOf("frm1601FQ:TaxWithheld_1")).toBe("true");
  expect(s.valueOf("frm1601FQ:txtAtcCode1")).toBe("WI226");
  expect(s.valueOf("frm1601FQ:txtTaxBase1")).toBe("1,000.00");
  s.dispose();
});

test("1701 foreign tax No with typing pending: Cancel forgets both previews", async () => {
  createDemoTaxpayer();
  const t: FormTarget = { tin: DEMO.tin, formCode: "1701", year: 2025, period: 0, mode: "return" };
  const s = await opened(t);
  s.choose({ "frm1701:rdoPg1I13ForeignTaxCreditsYes": "true" });
  s.edit("frm1701:txtPg1I14ForeignTaxNumber", "FTN-42");
  await s.idle();
  expect(s.valueOf("frm1701:rdoPg1I13ForeignTaxCreditsYes")).toBe("true");
  expect(s.valueOf("frm1701:txtPg1I14ForeignTaxNumber")).toBe("FTN-42");

  const generations: number[] = [];
  const host = bir as { -readonly [K in keyof typeof bir]: (typeof bir)[K] };
  const original = host.screen_form_forget_inline_clearances;
  host.screen_form_forget_inline_clearances = (draft, generation, gates) => {
    generations.push(generation);
    return original(draft, generation, gates);
  };
  try {
    // Typing is still pending when the choice is made. The choice first previews
    // the combined batch, then the choice alone; both reports are cancelled.
    s.edit("frm1701:txtPg1I33NumberOfAttachments", "2");
    s.choose({ "frm1701:rdoPg1I13ForeignTaxCreditsNo": "true", "frm1701:rdoPg1I13ForeignTaxCreditsYes": "false" });
    expect(s.overlay()?.kind).toBe("removal");
    s.cancelRemoval();
    expect(generations.length).toBe(2);
    expect(new Set(generations).size).toBe(2);
    await s.idle();
    expect(s.valueOf("frm1701:rdoPg1I13ForeignTaxCreditsYes")).toBe("true");
    expect(s.valueOf("frm1701:txtPg1I14ForeignTaxNumber")).toBe("FTN-42");
    expect(s.valueOf("frm1701:txtPg1I33NumberOfAttachments")).toBe("02");
  } finally {
    host.screen_form_forget_inline_clearances = original;
    s.dispose();
  }
});

test("a Form library sample is not autosaved until its period is set; Save as return asks for the period", async () => {
  const s = await opened({ tin: DEMO.tin, formCode: "2551Q", year: 0, period: 0, mode: "sample" });
  expect(s.header().sample).toBe(true);
  s.edit("txtATCAmt1", "750");
  await s.idle();
  expect(s.saveState()).toEqual({ state: "manual", message: "Sample · set its period to save" });
  expect(s.isSaved()).toBe(false);
  s.saveNow();
  expect(s.overlay()?.kind).toBe("sample-period");
  s.closeSamplePeriod();
  expect(s.overlay()).toBe(null);
  s.dispose();
});

test("Sample: typing 06/2025 in 1601C's filing-period box looks up that period and offers the existing return", async () => {
  createDemoTaxpayer();
  const saved = await bir.screen_form_open(DEMO.tin, "1601C", 2025, 6);
  bir.screen_form_save("1601C", saved.draft);

  const s = await opened({ tin: DEMO.tin, formCode: "1601C", year: 0, period: 0, mode: "sample" });
  const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.month.k === "frm1601c:txtMonth")!;
  s.edit(period.periodKey, "06/2025");
  await s.idle();
  expect(s.overlay()?.kind).toBe("existing");

  s.saveNow();
  expect(s.overlay()?.kind).not.toBe("sample-period");
  s.dispose();
});

test("Sample: a day that has a 1706 return offers another for it, and what was typed goes into the second one", async () => {
  createDemoTaxpayer();
  const stored = () => bir.list_returns("saved").filter((r) => r.form_code === "1706");
  const before = stored().length;
  const DATE = "frm1706:txtDateMonth#date";
  for (const sheets of ["2", "3"]) {
    const s = await opened({ tin: DEMO.tin, formCode: "1706", year: 0, period: 0, mode: "sample" });
    s.edit("frm1706:txtSheets", sheets);
    s.edit(DATE, "03/15/2026");
    await s.idle();
    if (sheets === "3") {
      const overlay = s.overlay();
      expect(overlay?.kind).toBe("existing");
      const offer = existingOfferFor((overlay as { existing: ScreenFormExisting }).existing);
      expect(offer.choices.map((c) => c.id)).toEqual(["load", "another", "keep"]);
      expect(offer.fastLane).toBe(false);
      s.takeExisting("another");
      await s.idle();
    }
    s.saveNow();
    await s.idle();
    expect(s.saveState().state).toBe("saved");
    expect(s.valueOf("frm1706:txtSheets")).toBe(sheets);
    s.dispose();
  }
  expect(stored().length).toBe(before + 2);
});

test("1706: Check's message about a day's other return has a button that opens it", async () => {
  createDemoTaxpayer();
  const asked: FormTarget[] = [];
  const made: FormSession[] = [];
  for (const sheets of ["4", "5"]) {
    const s = new FormSession({ tin: DEMO.tin, formCode: "1706", year: 0, period: 0, mode: "sample" }, { onOpen: (t) => void asked.push(t) });
    expect(await s.open()).toBe(null);
    await s.idle();
    s.edit("frm1706:txtDateMonth#date", "04/16/2026");
    await s.idle();
    if (s.overlay()?.kind === "existing") s.takeExisting("another");
    await s.idle();
    for (const [box, text] of [["txtSheets", sheets], ["txtTCT", "T-98765"], ["txtTINB1", "111"], ["txtTINB2", "222"], ["txtTINB3", "333"], ["txtBuyerName", "Ana Reyes"]]) s.edit(`frm1706:${box}`, text);
    await s.idle();
    s.saveNow();
    await s.idle();
    made.push(s);
  }
  const [first, second] = made;
  const row = second.itemIdForKey("frm1706:txtTCT")!;
  first.check();
  second.check();
  await second.idle();
  const others = second.row(row)().others;
  expect(others.map((o) => o.label)).toEqual(["Open that return"]);
  second.openOther(others[0].target);
  expect(asked.length).toBe(1);
  const opened = new FormSession(asked[0]);
  expect(await opened.open()).toBe(null);
  expect(opened.valueOf("frm1706:txtSheets")).toBe("4");
  for (const s of [...made, opened]) s.dispose();
});

test("A BIR confirmation two sent returns share is asked on the page, and the answer names one of them", async () => {
  createDemoTaxpayer();
  const host = bir as { -readonly [K in keyof typeof bir]: (typeof bir)[K] };
  const real = { open: host.screen_form_open, answer: host.screen_form_receipt_answer };
  const sent = "2026-09-18T07:05:00Z";
  let question: ReceiptQuestion | null = {
    receipt_id: 7,
    received: "18 September 2026, 03:13 PM",
    returns: [
      { draft_id: 2, party: "Buyer: Ben Cruz", amount: 90000, submitted_at: sent },
      { draft_id: 1, party: "Buyer: Ana Reyes", amount: 60000, submitted_at: sent },
    ],
  };
  const answers: unknown[][] = [];
  host.screen_form_open = (async (...args: Parameters<typeof real.open>) => ({
    ...(await real.open(...args)),
    status: "Submitted",
    editable: false,
    submitted_at: sent,
    receipt_question: question,
  })) as typeof real.open;
  host.screen_form_receipt_answer = (_code, _draft, receipt, draft) => {
    answers.push([receipt, draft]);
    question = null;
    return true;
  };
  try {
    const s = await opened({ tin: DEMO.tin, formCode: "1706", year: 2026, period: 9, mode: "return" });
    const asked = s.header().receiptQuestion!;
    expect(asked.choices.map((c) => c.id)).toEqual([2, 1]);
    expect(asked.choices[1].label).toBe("The other return");
    expect(asked.choices[1].says).toContain("Buyer: Ana Reyes · ₱60,000.00 · sent ");
    // "I don't know" puts it away until the return is opened again.
    s.answerReceipt(null);
    expect(s.header().receiptQuestion).toBe(null);
    expect(await s.open()).toBe(null);
    await s.idle();
    expect(s.header().receiptQuestion?.choices.length).toBe(2);
    expect(answers).toEqual([]);
    s.answerReceipt(1);
    await s.idle();
    expect(answers).toEqual([[7, 1]]);
    expect(s.header().receiptQuestion).toBe(null);
    s.dispose();
  } finally {
    host.screen_form_open = real.open;
    host.screen_form_receipt_answer = real.answer;
  }
});

test("1600WP: changing the From date from May 10 to May 15 updates both ends without a box message", async () => {
  const s = await opened({ tin: DEMO.tin, formCode: "1600WP", year: 2025, period: 5, mode: "return" });
  const fromMonth = "frm1600WP:DateWithholdingMonth";
  const fromDay = "frm1600WP:DateWithholdingDay";
  const toDay = "frm1600WP:DateWithholdingToDay";
  const item = s.schema!.parts.flatMap((part) => part.items).find((it) =>
    dateRanges(it).some((range) => range.from.anchor === fromMonth),
  )!;
  expect(item).toBeDefined();

  s.edit(`${fromMonth}#date`, "05/10/2025");
  await s.idle();
  expect(s.valueOf(fromDay)).toBe("10");
  expect(s.valueOf(toDay)).toBe("10");

  s.edit(`${fromMonth}#date`, "05/15/2025");
  await s.idle();
  expect(s.valueOf(fromDay)).toBe("15");
  expect(s.valueOf(toDay)).toBe("15");
  expect(s.row(s.itemIdForKey(fromMonth)!)().boxMessages).toEqual([]);
  s.dispose();
});

test("Sample: an unfinished 1702EX year holds its period edits; a complete year commits, and blur commits too", async () => {
  createDemoTaxpayer();
  const target = { tin: DEMO.tin, formCode: "1702EX", year: 0, period: 0, mode: "sample" } as FormTarget;

  // Mid-typing "12/20" must not be read as December 2020: no lookup, no rebuilt or saved 2020 return, no autosave.
  const s = await opened(target);
  const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.year.k === "frm1702EX:txtPg1I2YearEnd")!;
  s.edit(period.periodKey, "12/20");
  await s.idle();
  expect(s.box(period.periodKey).value()).toBe("12/20"); // the box keeps what was typed
  expect(s.valueOf(period.year.k)).toBe("");
  expect(s.overlay()).toBe(null);
  expect(s.saveState()).toEqual({ state: "manual", message: "Sample · set its period to save" });
  expect(bir.list_returns("saved").filter((r) => r.form_code === "1702EX" && r.taxable_year === 2020)).toEqual([]);

  // A finished four-digit year commits at once: December 2025 is looked up (the two-digit box then holds "25").
  s.edit(period.periodKey, "12/2025");
  await s.idle();
  expect(s.valueOf(period.year.k)).toBe("25");
  s.saveNow();
  expect(s.overlay()?.kind).not.toBe("sample-period");
  s.dispose();

  // Held edits also land when the box is left: "12/20" commits as December 2020 on blur.
  const blurred = await opened(target);
  blurred.edit(period.periodKey, "12/20");
  blurred.blur(period.periodKey);
  await blurred.idle();
  expect(blurred.valueOf(period.year.k)).toBe("20");
  blurred.saveNow();
  expect(blurred.overlay()?.kind).not.toBe("sample-period");
  blurred.dispose();
});

test("Sample: retyping over a held 1702EX period year drops the hold; blur commits nothing stale", async () => {
  createDemoTaxpayer();
  const target = { tin: DEMO.tin, formCode: "1702EX", year: 0, period: 0, mode: "sample" } as FormTarget;
  const yearKey = "frm1702EX:txtPg1I2YearEnd";
  const fresh = async () => {
    const s = await opened(target);
    const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.year.k === yearKey)!;
    s.edit(period.periodKey, "12/20"); // held, not looked up
    return { s, period };
  };

  // "12/20" held, then backspaced to "12/2" (a period text that refuses): blur must not commit December 2020.
  {
    const { s, period } = await fresh();
    const before = bir.list_returns("saved").filter((r) => r.form_code === "1702EX").length;
    s.edit(period.periodKey, "12/2");
    s.blur(period.periodKey);
    await s.idle();
    expect(s.valueOf(yearKey)).toBe("");
    expect(s.overlay()).toBe(null);
    expect(s.saveState()).toEqual({ state: "manual", message: "Sample · set its period to save" });
    s.saveNow();
    await s.idle();
    expect(s.overlay()?.kind).toBe("sample-period");
    expect(bir.list_returns("saved").filter((r) => r.form_code === "1702EX").length).toBe(before);
    s.dispose();
  }

  // Same for an out-of-range month: "13/20" refuses, so the held "12/20" is gone before blur.
  {
    const { s, period } = await fresh();
    const before = bir.list_returns("saved").filter((r) => r.form_code === "1702EX").length;
    s.edit(period.periodKey, "13/20");
    s.blur(period.periodKey);
    await s.idle();
    expect(s.valueOf(yearKey)).toBe("");
    expect(s.saveState()).toEqual({ state: "manual", message: "Sample · set its period to save" });
    s.saveNow();
    await s.idle();
    expect(s.overlay()?.kind).toBe("sample-period");
    expect(bir.list_returns("saved").filter((r) => r.form_code === "1702EX").length).toBe(before);
    s.dispose();
  }

  // And a three-digit year is still mid-typing: nothing commits on blur, and a finished year still works after it.
  {
    const { s, period } = await fresh();
    s.edit(period.periodKey, "12/202");
    s.blur(period.periodKey);
    await s.idle();
    expect(s.valueOf(yearKey)).toBe("");
    expect(s.saveState()).toEqual({ state: "manual", message: "Sample · set its period to save" });
    s.edit(period.periodKey, "12/2025");
    await s.idle();
    s.saveNow();
    expect(s.overlay()?.kind).not.toBe("sample-period");
    s.dispose();
  }
});

test("Sample: restoring a refused period with no other edit creates no return", async () => {
  const target: FormTarget = { tin: DEMO.tin, formCode: "1601C", year: 0, period: 0, mode: "sample" };
  const s = await opened(target);
  const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.month.k === "frm1601c:txtMonth")!;
  const saved = () => bir.list_returns("saved").filter((r) => r.form_code === "1601C" && r.taxable_year === 2025 && r.period === 11);
  expect(saved()).toEqual([]);

  s.edit(period.periodKey, "11/2025");
  await s.idle();
  const before = s.saveState();
  s.edit(period.periodKey, "13/2025");
  await s.idle();
  expect(s.boxMessageOf(period.month.k)).toBeTruthy();
  s.edit(period.periodKey, "11/2025");
  await s.idle();
  // The save line is back to what it said before the refusal, not "set its period to save".
  expect(s.saveState()).toEqual(before);
  s.dispose();
  expect(saved()).toEqual([]);
});

test("Sample: correcting 09/202 to 09/2025 autosaves the statutory minimum wage", async () => {
  const target: FormTarget = { tin: DEMO.tin, formCode: "1601C", year: 0, period: 0, mode: "sample" };
  const s = await opened(target);
  const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.month.k === "frm1601c:txtMonth")!;
  const saved = () => bir.list_returns("saved").filter((r) => r.form_code === "1601C" && r.taxable_year === 2025 && r.period === 9);
  expect(saved()).toEqual([]);

  s.edit(period.periodKey, "09/2025");
  await s.idle();
  s.edit(period.periodKey, "09/202");
  await s.idle();
  s.edit("frm1601c:txtTax15", "1234");
  await s.idle();
  s.edit(period.periodKey, "09/2025");
  await s.idle();
  s.dispose();

  const again = await opened({ ...target, year: 2025, period: 9, mode: "return" });
  expect(again.valueOf("frm1601c:txtTax15")).toBe("1,234.00");
  expect(saved()).toHaveLength(1);
  again.dispose();
});

test("Sample: an incomplete 1601C year cannot save under the previous resolved period", async () => {
  createDemoTaxpayer();
  const target: FormTarget = { tin: DEMO.tin, formCode: "1601C", year: 0, period: 0, mode: "sample" };
  const s = await opened(target);
  const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.month.k === "frm1601c:txtMonth")!;
  const saved = () => bir.list_returns("saved").filter((r) => r.form_code === "1601C" && r.taxable_year === 2025 && r.period === 8);
  expect(saved()).toEqual([]);

  s.edit(period.periodKey, "08/2025");
  await s.idle();
  expect(saved()).toEqual([]);
  s.edit(period.periodKey, "08/202");
  await s.idle();
  s.saveNow();
  await s.idle();
  expect(s.overlay()?.kind).toBe("sample-period");
  expect(saved()).toEqual([]);

  s.closeSamplePeriod();
  s.edit(period.periodKey, "08/2025");
  await s.idle();
  s.saveNow();
  await s.idle();
  expect(s.overlay()?.kind).not.toBe("sample-period");
  expect(saved()).toHaveLength(1);
  s.dispose();
});

test("Sample: 1600PT and 1600VT take a four-digit year for their period, typed or picked on the month grid", async () => {
  createDemoTaxpayer();
  for (const [code, yearKey] of [
    ["1600PT", "frm1600PT:txtPg1I1Year"],
    ["1600VT", "frm1600VT:txtPg1I1Year"],
  ] as const) {
    const target: FormTarget = { tin: DEMO.tin, formCode: code, year: 0, period: 0, mode: "sample" };
    const saved = await bir.screen_form_open(DEMO.tin, code, 2025, 6);
    bir.screen_form_save(code, saved.draft);

    // Typed: the stored 2025-06 return is offered.
    let s = await opened(target);
    const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.year.k === yearKey)!;
    s.edit(period.periodKey, "06/2025");
    await s.idle();
    expect(s.overlay()?.kind).toBe("existing");
    s.dispose();

    // The month-grid pick offers it too.
    s = await opened(target);
    s.pickPeriodMonth(period, 6, 2025);
    await s.idle();
    expect(s.overlay()?.kind).toBe("existing");
    s.dispose();

    // A period with no stored return prepares a fresh sample: Save goes on without the period dialog.
    s = await opened(target);
    s.edit(period.periodKey, "07/2025");
    await s.idle();
    expect(s.overlay()).toBe(null);
    const stored = () => bir.list_returns("saved").filter((r) => r.form_code === code && r.taxable_year === 2025 && r.period === 7);
    expect(stored()).toEqual([]);
    s.saveNow();
    await s.idle();
    expect(s.overlay()?.kind).not.toBe("sample-period");
    // The save itself went through: a failed write only shows in the save state, so check the state and the stored return.
    expect(s.saveState().state).toBe("saved");
    expect(stored().length).toBe(1);
    s.dispose();
  }
});

test("Sample: a four-digit year below 1900 (12/0025) on 1702EX is not read as 2025", async () => {
  createDemoTaxpayer();
  const s = await opened({ tin: DEMO.tin, formCode: "1702EX", year: 0, period: 0, mode: "sample" });
  const yearKey = "frm1702EX:txtPg1I2YearEnd";
  const period = s.schema!.parts.flatMap((part) => part.items.flatMap(onePeriods)).find((p) => p.year.k === yearKey)!;
  const before = bir.list_returns("saved").filter((r) => r.form_code === "1702EX").length;
  s.edit(period.periodKey, "12/0025");
  await s.idle();
  // The host gets all four digits and refuses year 25: the two-digit box never holds "25" (which would mean 2025).
  expect(s.valueOf(yearKey)).not.toBe("25");
  expect(s.overlay()).toBe(null);
  expect(s.saveState()).toEqual({ state: "manual", message: "Sample · set its period to save" });
  s.saveNow();
  await s.idle();
  expect(s.overlay()?.kind).toBe("sample-period");
  expect(bir.list_returns("saved").filter((r) => r.form_code === "1702EX").length).toBe(before);
  s.dispose();
});

test("the three heaviest forms build a session without error", async () => {
  createDemoTaxpayer();
  const counts: Record<string, number> = {};
  for (const code of ["1702RT", "1700", "1701"]) {
    const s = new FormSession({ tin: DEMO.tin, formCode: code, year: 2025, period: 0, mode: "return" });
    expect(await s.open()).toBe(null);
    await s.idle();
    expect(s.header().error).toBe("");
    counts[code] = s.fieldCount();
    s.dispose();
  }
  expect(counts).toEqual({ "1702RT": 362, "1700": 289, "1701": 379 }); // PR 3: each year-end pair is one period field; 1702RT's name is one box
});

test("preview click mapping: the TIN lights its four boxes, split options box alone, unmapped keys give nothing", async () => {
  const s = await opened();
  // Page 1's digit groups: multi, the TIN's row, the first box focused.
  const tin = s.resolvePreviewCell("p1c20", "frm2551Qv2018:txtTIN1");
  expect(tin).not.toBe(null);
  expect(tin!.mode).toBe("multi");
  expect(tin!.groupId.startsWith("tin:")).toBe(true);
  expect(tin!.focusKey).toBe("frm2551Qv2018:txtTIN1");
  // Page 2's 14-slot comb: a single box on itself.
  const comb = s.resolvePreviewCell("p2c5", "derived:tin_digits");
  expect(comb).not.toBe(null);
  expect(comb!.mode).toBe("single");
  expect(comb!.rowId).toBe(tin!.rowId);
  // Calendar vs Fiscal: single boxes, the same row.
  const cal = s.resolvePreviewCell("p1c7", "frm2551Qv2018:forThe_1");
  const fisc = s.resolvePreviewCell("p1c8", "frm2551Qv2018:forThe_2");
  expect(cal).not.toBe(null);
  expect(fisc).not.toBe(null);
  expect(cal!.mode).toBe("single");
  expect(fisc!.mode).toBe("single");
  expect(cal!.rowId).toBe(fisc!.rowId);
  expect(cal!.groupId).not.toBe(fisc!.groupId);
  // A money amount: peso and cents union on the one key.
  const money = s.resolvePreviewCell("p1c55", "frm2551Qv2018:txt15");
  expect(money).not.toBe(null);
  expect(money!.mode).toBe("union");
  expect(money!.focusKey).toBe("frm2551Qv2018:txt15");
  // Nothing on the form page: never a target.
  expect(s.resolvePreviewCell("p1c0", "")).toBe(null);
  expect(s.resolvePreviewCell("p1c116", "")).toBe(null);
  expect(s.resolvePreviewCell("p1c999", "frm2551Qv2018:noSuchBox")).toBe(null);
  s.dispose();
  // A disposed session resolves nothing either.
  expect(s.resolvePreviewCell("p1c20", "frm2551Qv2018:txtTIN1")).toBe(null);
});

test("Form guide: a printed box another answer keeps shut leads to that answer with what opens it, and to its own field once open", async () => {
  const s = await opened({ tin: DEMO.tin, formCode: "1602Q", year: 2025, period: 3, mode: "return" });
  const row28 = s.itemIdForKey("frm1602Q:txt28")!;
  // Item 28 is not negative: its over-remittance choices are shut; each printed box leads to item 28 and names what opens it.
  for (const [cell, key] of [["p1c118", "frm1602Q:OverRemittance1"], ["p1c119", "frm1602Q:OverRemittance2"], ["p1c117", "frm1602Q:OverRemittance3"]]) {
    const gate = s.resolvePreviewCell(cell, key);
    expect(gate?.rowId).toBe(row28);
    expect(gate?.gate?.key).toBe(key);
    expect(gate?.gate?.hint).toContain("item 28 below zero");
  }
  const shut = s.resolvePreviewCell("p1c118", "frm1602Q:OverRemittance1")!;
  expect(s.row(row28)().gateHint).toBe("");
  expect(s.focusPreviewTarget(shut)).toBe(true);
  expect(s.row(row28)().gateHint).toBe(shut.gate!.hint);
  expect(s.rowHighlight(row28)().seq).toBeGreaterThan(0);
  // An over-remittance from the previous quarter makes item 28 negative: the choices open, lead to themselves, and the hint goes.
  s.edit("frm1602Q:txt21", "5000");
  s.blur("frm1602Q:txt21");
  await s.idle();
  const refund = s.resolvePreviewCell("p1c118", "frm1602Q:OverRemittance1");
  expect(refund?.gate).toBe(undefined);
  expect(refund!.mode).toBe("single");
  expect(s.row(row28)().gateHint).toBe("");
  s.dispose();
});

test("Form guide: 1700 page 2's Part V boxes lead to their fields, locked ones too; Schedule 1's rows lead to Add row until added", async () => {
  const s = await opened({ tin: DEMO.tin, formCode: "1700", year: 2025, period: 0, mode: "return" });
  for (let n = 42; n <= 59; n++) {
    const a = s.resolvePreviewCell(`p2-${n}A`, `derived:amount_${n}A`);
    expect([n, a?.focusKey, a?.gate]).toEqual([n, `frm1700:txtPg2I${n}A`, undefined]);
    // Column B (the spouse) leads to its own field while the page draws it, else to the answer that opens it.
    const b = s.resolvePreviewCell(`p2-${n}B`, `derived:amount_${n}B`);
    expect([n, b !== null]).toEqual([n, true]);
    expect([n, b!.gate ? b!.gate.key : b!.focusKey]).toEqual([n, `frm1700:txtPg2I${n}B`]);
  }
  const name1 = "frm1700:txtPg2I1PartVIEmployerName1";
  const schedule = s.itemIdForKey(name1)!;
  // No row added: row 1's printed boxes lead to the schedule's Add row (nothing prints there).
  const empty = s.resolvePreviewCell("p2c73", name1);
  expect(empty?.rowId).toBe(schedule);
  expect(empty?.focusKey).toBe(`add-row:${schedule}`);
  expect(empty?.scheduleRow).toBe(undefined);
  // Row 1 added: its boxes open row 1; row 2's still lead to Add row.
  s.edit(name1, "SAMPLE EMPLOYER");
  s.blur(name1);
  await s.idle();
  const added = s.resolvePreviewCell("p2c73", name1);
  expect(added?.scheduleRow).toBe(0);
  expect(added?.focusKey).not.toBe(`add-row:${schedule}`);
  expect(s.resolvePreviewCell("p2c78", "frm1700:txtPg2I2PartVIEmployerName1")?.focusKey).toBe(`add-row:${schedule}`);
  s.dispose();
});

test("Form guide: 0605's No. of installment leads to item 18 until Installment is picked, then to its own field", async () => {
  const s = await opened({ tin: DEMO.tin, formCode: "0605", year: 2025, period: 1, mode: "return" });
  const key = "frm0605:txtNumOfInstallment";
  const row18 = s.itemIdForKey(key)!;
  const shut = s.resolvePreviewCell("p1c46", key);
  expect(shut?.rowId).toBe(row18);
  expect(shut?.focusKey).toBe(`radio:${row18}`);
  expect(shut?.gate?.hint).toMatch(/^Choose Installment on item 18 to fill /);
  s.pickRadio("frm0605:itemModeOfPayment:_1");
  await s.idle();
  const open = s.resolvePreviewCell("p1c46", key);
  expect(open?.gate).toBe(undefined);
  expect(open?.focusKey).toBe(key);
  s.dispose();
});

test("Form guide: 1602Q's printed name, address and relief lead to their fields, and a focused field lights every box it prints", async () => {
  const s = await opened({ tin: DEMO.tin, formCode: "1602Q", year: 2025, period: 3, mode: "return" });
  const name = "frm1602Q:txtTaxpayerName";
  // Item 8 on page 1 and its copy in page 2's header both lead to the one name field.
  expect(s.resolvePreviewCell("p1c37", name)?.focusKey).toBe(name);
  expect(s.resolvePreviewCell("p2c6", "frm1602Q:txtPage2Agent")?.focusKey).toBe(name);
  // Item 9's two printed lines lead to the address field.
  expect(s.resolvePreviewCell("p1c39", "derived:address_line1")?.focusKey).toBe("frm1602Q:txtAddress");
  expect(s.resolvePreviewCell("p1c40", "derived:line:address_line2")?.focusKey).toBe("frm1602Q:txtAddress");
  // Item 13A's printed words lead to the relief choice once item 13 is Yes; while it is No they lead to item 13.
  const relief = s.resolvePreviewCell("p1c52", "derived:line:tax_relief_specify");
  expect(relief?.gate?.key).toBe("frm1602Q:lstSpecialTax");
  expect(relief?.focusKey).toBe(`radio:${relief!.rowId}`);
  s.pickRadio("frm1602Q:OptSpecialTax1");
  await s.idle();
  expect(s.resolvePreviewCell("p1c52", "derived:line:tax_relief_specify")?.focusKey).toBe("frm1602Q:lstSpecialTax");
  // Page to preview: nothing lights before a field is focused; then every box of that field, on every page.
  expect(s.guideCell("p1c37", name)).toBe(false);
  s.focus(name);
  expect(s.guideCell("p1c37", name)).toBe(true);
  expect(s.guideCell("p2c6", "frm1602Q:txtPage2Agent")).toBe(true);
  expect(s.guideCell("p1c39", "derived:address_line1")).toBe(false);
  s.blur(name);
  s.focus("frm1602Q:txtAddress");
  expect(s.guideCell("p1c39", "derived:address_line1")).toBe(true);
  expect(s.guideCell("p1c40", "derived:line:address_line2")).toBe(true);
  expect(s.guideCell("p2c6", "frm1602Q:txtPage2Agent")).toBe(false);
  s.blur("frm1602Q:txtAddress");
  s.dispose();
});

test("Form guide: the page of a stored return owns its preview as it opens, with no Print; another return's page does not", async () => {
  // Q1 is stored (the autosave test above): its preview's key is its row's, the one the Rust side gives the preview.
  const s = await opened();
  expect(s.isSaved()).toBe(true);
  const key = storedPreviewKey(s.draft()) ?? "";
  expect(key).toBe(`draft-${(s.draft() as { id: number }).id}`);
  // What the preview's canvases ask on a hover, then on a click: the page answers though it pressed no Print.
  const tin = resolvePreviewCell(key, "p1c20", "frm2551Qv2018:txtTIN1");
  expect(tin).not.toBe(null);
  expect(focusPreviewTarget(key, tin!)).toBe(true);
  expect(s.rowHighlight(tin!.rowId)().seq).toBeGreaterThan(0);
  // The page goes while the preview stays open: nothing answers it. Made again, the page answers at once.
  s.dispose();
  expect(resolvePreviewCell(key, "p1c20", "frm2551Qv2018:txtTIN1")).toBe(null);
  expect(focusPreviewTarget(key, tin!)).toBe(false);
  const again = await opened();
  expect(resolvePreviewCell(key, "p1c20", "frm2551Qv2018:txtTIN1")).not.toBe(null);
  expect(focusPreviewTarget(key, tin!)).toBe(true);
  expect(again.rowHighlight(tin!.rowId)().seq).toBeGreaterThan(0);
  again.dispose();
  // Another return of the same form is another row: Q1's preview is not its page's.
  const q2 = await opened({ ...Q1, period: 2 });
  expect(resolvePreviewCell(key, "p1c20", "frm2551Qv2018:txtTIN1")).toBe(null);
  expect(focusPreviewTarget(key, tin!)).toBe(false);
  q2.dispose();
});

test("Form guide: a page that goes takes only its own bridge, and a page opened over another gives the answer back as it closes", async () => {
  const s = await opened();
  expect(s.isSaved()).toBe(true);
  const key = storedPreviewKey(s.draft()) ?? "";
  const hover = () => resolvePreviewCell(key, "p1c20", "frm2551Qv2018:txtTIN1");
  const tin = hover();
  expect(tin).not.toBe(null);
  // The page is made again before the old one goes, so the old page's leave runs last: the new page keeps answering.
  const again = await opened();
  s.dispose();
  expect(hover()).not.toBe(null);
  expect(focusPreviewTarget(key, tin!)).toBe(true);
  expect(again.rowHighlight(tin!.rowId)().seq).toBeGreaterThan(0);
  expect(s.rowHighlight(tin!.rowId)().seq).toBe(0);
  // Another return's page opens over it: Q1's preview is not the page on top's. It closes, and Q1's page, still
  // open beneath, answers the hover and the click again.
  const q2 = await opened({ ...Q1, period: 2 });
  expect(hover()).toBe(null);
  expect(focusPreviewTarget(key, tin!)).toBe(false);
  q2.dispose();
  const seq = again.rowHighlight(tin!.rowId)().seq;
  expect(hover()).not.toBe(null);
  expect(focusPreviewTarget(key, tin!)).toBe(true);
  expect(again.rowHighlight(tin!.rowId)().seq).toBeGreaterThan(seq);
  again.dispose();
  expect(hover()).toBe(null);
});

test("Print dispatch passes the session draft object to screen_form_print unchanged", async () => {
  const s = await opened();
  s.saveNow();
  await s.idle();
  const draft = s.draft()!;
  // The print-chain facts are inside this one object: its stored draft id is
  // the preview key source, and receipt/test-send state rides in its flattened
  // lifecycle fields. The dispatch must hand the host that object, not a copy
  // or a reconstruction.
  expect((draft as { id?: number }).id).toBeGreaterThan(0);
  expect(Object.prototype.hasOwnProperty.call(draft, "receipt_id")).toBe(true);
  expect(Object.prototype.hasOwnProperty.call(draft, "submission_attempts")).toBe(true);

  const native = Print as unknown as { previewsNatively: () => boolean };
  const realNative = native.previewsNatively;
  native.previewsNatively = () => true;
  const door = bir as unknown as { screen_form_print: (...args: unknown[]) => { render_key: string; preview_key: string } };
  const realPrint = door.screen_form_print;
  const seen: unknown[][] = [];
  door.screen_form_print = (...args: unknown[]) => {
    seen.push(args);
    return { render_key: "print-state-v1:dispatch-test", preview_key: "dispatch-test" };
  };
  try {
    s.print();
    expect(seen.length).toBe(1);
    expect(seen[0].length).toBe(2);
    expect(seen[0][0]).toBe("2551Q");
    expect(seen[0][1]).toBe(draft);
    expect((seen[0][1] as { id?: number }).id).toBe((draft as { id?: number }).id);
    expect((seen[0][1] as { receipt_id?: unknown }).receipt_id).toBe((draft as { receipt_id?: unknown }).receipt_id);
    expect((seen[0][1] as { submission_attempts?: unknown }).submission_attempts).toBe((draft as { submission_attempts?: unknown }).submission_attempts);
  } finally {
    door.screen_form_print = realPrint;
    native.previewsNatively = realNative;
    s.dispose();
  }
});

test("Form guide: the preview a sample's Print opened is the page's only while the page shows that sample", async () => {
  createDemoTaxpayer();
  // A headless session has no preview window: Print previews "natively" here, so print() goes on to the host's door.
  const native = Print as unknown as { previewsNatively: () => boolean };
  const realNative = native.previewsNatively;
  native.previewsNatively = () => true;
  // The key the host gives the sample's preview, read off the door's own answer.
  const door = bir as unknown as { screen_form_print_sample: (...args: unknown[]) => { preview_key: string } };
  const realPrint = door.screen_form_print_sample;
  let key = "";
  door.screen_form_print_sample = (...args: unknown[]) => {
    const printed = realPrint(...args);
    key = printed.preview_key;
    return printed;
  };
  const s = await opened({ tin: DEMO.tin, formCode: "2551Q", year: 0, period: 0, mode: "sample" });
  try {
    s.print();
    await s.idle();
    // A sample has no stored row: its preview's key is the one its Print returned, and the page owns that preview.
    expect(key).not.toBe("");
    expect(storedPreviewKey(s.draft())).toBe(null);
    expect(resolvePreviewCell(key, "p1c20", "frm2551Qv2018:txtTIN1")).not.toBe(null);
    // The page now shows the stored Q1 return (as when the filer loads the return the sample's period already has).
    // The sample's preview, still open, is not that return's; the return's own preview is the page's with no Print.
    expect(await s.open(Q1)).toBe(null);
    await s.idle();
    expect(s.isSaved()).toBe(true);
    expect(resolvePreviewCell(key, "p1c20", "frm2551Qv2018:txtTIN1")).toBe(null);
    expect(focusPreviewTarget(key, { groupId: "tin", mode: "multi", rowId: "0:0" })).toBe(false);
    expect(resolvePreviewCell(storedPreviewKey(s.draft()) ?? "", "p1c20", "frm2551Qv2018:txtTIN1")).not.toBe(null);
  } finally {
    door.screen_form_print_sample = realPrint;
    native.previewsNatively = realNative;
    s.dispose();
  }
});

test("preview click mapping: a tick box among several names its own control, a radio its group and a checkbox itself", () => {
  // An item that draws a radio group and checkboxes (as 1600WP's and 1707's ATC picks do).
  const field = (k: string, t: "chk" | "radio" | "text", grp?: string) => ({ k, l: k, t, ...(grp ? { grp } : {}) });
  const item: SchemaItem = { no: "", l: "Alphanumeric Tax Code", p: 1, f: [field("chkA", "chk"), field("chkB", "chk"), field("pickA", "radio"), field("pickB", "radio"), field("note", "text")] };
  // A checkbox is a box of its own: its own key, never the radio group's.
  expect(splitOptionKey(item, "3:2", "chkA")).toBe("chkA");
  expect(splitOptionKey(item, "3:2", "chkB")).toBe("chkB");
  // A radio is its one-answer group.
  expect(splitOptionKey(item, "3:2", "pickA")).toBe("radio:3:2");
  expect(splitOptionKey(item, "3:2", "pickB")).toBe("radio:3:2");
  // Each answer is a key of the very control rows.tsx draws for that box: the focus and the pulse go by these keys.
  const controls = controlGroups(item, "3:2");
  for (const key of ["chkA", "chkB", "pickA", "pickB"]) {
    const named = splitOptionKey(item, "3:2", key) ?? "";
    expect(named).not.toBe("");
    expect(controls.find((c) => c.members.includes(key))?.keys ?? []).toContain(named);
  }
  // A text box, a key the item does not have, and a lone tick box are no split options.
  expect(splitOptionKey(item, "3:2", "note")).toBe(null);
  expect(splitOptionKey(item, "3:2", "other")).toBe(null);
  const lone: SchemaItem = { no: "", l: "One of each", p: 1, f: [field("only", "chk"), field("single", "radio")] };
  expect(splitOptionKey(lone, "0:0", "only")).toBe(null);
  expect(splitOptionKey(lone, "0:0", "single")).toBe(null);
  // An item of two one-answer groups beside its checkboxes: the first group keeps the row's id, the second takes "-g1".
  const two: SchemaItem = { no: "", l: "Two groups", p: 1, f: [field("a1", "radio", "a"), field("a2", "radio", "a"), field("b1", "radio", "b"), field("b2", "radio", "b"), field("c1", "chk"), field("c2", "chk")] };
  expect(splitOptionKey(two, "4:0", "a2")).toBe("radio:4:0");
  expect(splitOptionKey(two, "4:0", "b1")).toBe("radio:4:0-g1");
  expect(splitOptionKey(two, "4:0", "c2")).toBe("c2");
});

test("preview click mapping: a field of a multi-field row resolves to its own control, and the pulse carries it", async () => {
  const s = await opened();
  // Item 9's row holds the address AND the ZIP: each print cell names its own box, not the row.
  const zip = s.resolvePreviewCell("p1c35", "frm2551Qv2018:zipCode");
  expect(zip).not.toBe(null);
  expect(zip!.rowId).toBe("1:3");
  expect(zip!.focusKey).toBe("frm2551Qv2018:zipCode");
  const line1 = s.resolvePreviewCell("p1c32", "derived:address_line1");
  const line2 = s.resolvePreviewCell("p1c33", "derived:line:address_line2");
  expect(line1!.focusKey).toBe("frm2551Qv2018:registeredAddress");
  expect(line2!.focusKey).toBe("frm2551Qv2018:registeredAddress");
  expect(line1!.rowId).toBe("1:3");
  // The click's pulse carries the field key: rows.tsx pulses just that control's frame.
  expect(s.focusPreviewTarget(zip!)).toBe(true);
  expect(s.rowHighlight("1:3")().seq).toBeGreaterThan(0);
  expect(s.rowHighlight("1:3")().key).toBe("frm2551Qv2018:zipCode");
  expect(s.focusPreviewTarget(line1!)).toBe(true);
  expect(s.rowHighlight("1:3")().key).toBe("frm2551Qv2018:registeredAddress");

  // Item 12's Yes/No charboxes name the radio group; 12A's specify line names its own box, never the radio.
  const yes = s.resolvePreviewCell("p1c43", "frm2551Qv2018:taxTreaty_1");
  const no = s.resolvePreviewCell("p1c44", "frm2551Qv2018:taxTreaty_2");
  expect(yes!.rowId).toBe("1:6");
  expect(yes!.focusKey).toBe("radio:1:6");
  expect(no!.focusKey).toBe("radio:1:6");
  // 12A's box leads to item 12's answer while item 12 is No, and to its own field once item 12 is Yes.
  expect(s.resolvePreviewCell("p1c42", "derived:line:tax_relief_specify")?.gate?.hint).toMatch(/^Choose Yes on item 12 to fill /);
  s.pickRadio("frm2551Qv2018:taxTreaty_1");
  await s.idle();
  const specify = s.resolvePreviewCell("p1c42", "derived:line:tax_relief_specify");
  expect(specify).not.toBe(null);
  expect(specify!.rowId).toBe("1:6");
  expect(specify!.focusKey).toBe("frm2551Qv2018:txtTaxReliefSpecify");
  expect(s.focusPreviewTarget(yes!)).toBe(true);
  expect(s.rowHighlight("1:6")().key).toBe("radio:1:6");
  expect(s.focusPreviewTarget(specify!)).toBe(true);
  expect(s.rowHighlight("1:6")().key).toBe("frm2551Qv2018:txtTaxReliefSpecify");

  // Item 17 too: the specify box and its amount are one row of two fields.
  const specify17 = s.resolvePreviewCell("p1c187", "frm2551Qv2018:txt17Specify");
  expect(specify17!.focusKey).toBe("frm2551Qv2018:txt17Specify");
  expect(s.focusPreviewTarget(specify17!)).toBe(true);
  expect(s.rowHighlight("2:3")().key).toBe("frm2551Qv2018:txt17Specify");
  s.dispose();
});

test("preview click mapping: single-control rows pulse as a row (the control layout rows.tsx draws)", async () => {
  const s = await opened();
  // rows.tsx decides row vs field from the control layout: one control means the row itself glows.
  const groupsOf = (rowId: string) => {
    const [pi, ii] = rowId.split(":").map(Number);
    return controlGroups(s.schema!.parts[pi].items[ii], rowId);
  };
  // The TIN grid, the Year Ended period and a lone money box are each ONE control: a click there is the row's.
  expect(groupsOf("1:0").length).toBe(1);
  expect(groupsOf("0:1").length).toBe(1);
  expect(groupsOf("2:1").length).toBe(1);
  // Item 9 (address + ZIP), item 12 (radio + specify) and item 17 (specify + amount) draw two controls each.
  expect(groupsOf("1:3").map((g) => g.keys[0])).toEqual(["frm2551Qv2018:registeredAddress", "frm2551Qv2018:zipCode"]);
  expect(groupsOf("1:6").map((g) => g.keys[0])).toEqual(["radio:1:6", "frm2551Qv2018:txtTaxReliefSpecify"]);
  expect(groupsOf("2:3").map((g) => g.keys[0])).toEqual(["frm2551Qv2018:txt17Specify", "frm2551Qv2018:txt17"]);
  // The tax agent's row: its number box apart from the issue/expiry range.
  expect(groupsOf("2:12").length).toBe(2);
  s.dispose();
});

test("preview click mapping: a click into an Additional-details fold opens the fold and pulses its one box", async () => {
  // 1602Q's schedule amounts sit in a real "Additional details" fold (row 6:0, four boxes, none gated).
  // Shut, the box cannot glow or take the keyboard at all, so the click opens the fold first.
  const s = await opened({ tin: DEMO.tin, formCode: "1602Q", year: 2025, period: 1, mode: "return" });
  const hit = s.resolvePreviewCell("p2c40", "frm1602Q:txtSched1Amount15");
  expect(hit).not.toBe(null);
  expect(hit!.rowId).toBe("6:0");
  expect(hit!.focusKey).toBe("frm1602Q:txtSched1Amount15");
  expect(s.moreOpen("6:0")).toBe(false);
  expect(s.focusPreviewTarget(hit!)).toBe(true);
  expect(s.moreOpen("6:0")).toBe(true);
  expect(s.rowHighlight("6:0")().key).toBe("frm1602Q:txtSched1Amount15");
  s.dispose();
});

test("preview click mapping: a filled schedule row is a union with its row index, an empty row leads to Add row", async () => {
  // A period no other test of this file touches (they share the one database).
  const s = await opened({ tin: DEMO.tin, formCode: "2551Q", year: 2024, period: 4, mode: "return" });
  // Row 2 is empty: it is not a row on the form page yet (row 1 starts with PT010 picked), so it leads to Add row.
  const unadded = s.resolvePreviewCell("p2c26", "txtATCAmt2");
  expect(unadded?.focusKey).toBe(`add-row:${unadded!.rowId}`);
  expect(unadded?.scheduleRow).toBe(undefined);
  // Row 1's pre-picked ATC already makes it a row on the form page.
  expect(s.resolvePreviewCell("p2c15", "txtATCAmt1")).not.toBe(null);
  s.edit("txtATCAmt1", "10000");
  await s.idle();
  const hit = s.resolvePreviewCell("p2c15", "txtATCAmt1");
  expect(hit).not.toBe(null);
  expect(hit!.mode).toBe("union");
  expect(hit!.scheduleRow).toBe(0);
  expect(hit!.groupId).toBe(`sched:${hit!.rowId}:0`);
  // The printed ATC cell of the same row lands on the same row.
  const atc = s.resolvePreviewCell("p2c14", "derived:sched1_atc1");
  expect(atc).not.toBe(null);
  expect(atc!.rowId).toBe(hit!.rowId);
  expect(atc!.scheduleRow).toBe(0);
  // A click reveals the row, pulses the highlight and names the schedule row.
  expect(s.focusPreviewTarget(hit!)).toBe(true);
  const pulse = s.scheduleHighlight();
  expect(pulse).not.toBe(null);
  expect(pulse!.row).toBe(0);
  expect(pulse!.seq).toBeGreaterThan(0);
  // Only the one schedule row glows: the table's own frame stays unlit.
  expect(s.rowHighlight(hit!.rowId)().seq).toBe(0);
  expect(s.reveal()?.row).toBe(hit!.rowId);
  // A plain field click pulses the row's own highlight instead.
  const money = s.resolvePreviewCell("p1c55", "frm2551Qv2018:txt15");
  expect(money).not.toBe(null);
  expect(s.focusPreviewTarget(money!)).toBe(true);
  expect(s.rowHighlight(money!.rowId)().seq).toBeGreaterThan(0);
  s.dispose();
});
