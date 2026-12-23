// G1 on the page: a box another answer keeps shut is not drawn — its testID is absent until the opener is
// answered, the row (number and title too) is absent while every drawn box is shut, and the "N items" counts
// follow the rows that draw. Phone (390 x 844) and desktop (1440 x 900); the demo taxpayer only.
import { expect, open, test } from "nsh/test";
import type { App } from "nsh/test";
import { warmForms } from "../../bir/testing";

warmForms();

const ENTRY = "./FormPageAny.tsx";
const SIZES = [
  { name: "phone", options: {} },
  { name: "desktop", options: { width: 1440, height: 900, platform: "macos" as const } },
] as const;

async function page(options: (typeof SIZES)[number]["options"], params: Record<string, unknown>): Promise<App> {
  const app = await open(ENTRY, { ...options, host: { params } });
  await app.waitFor("id:fp-part-0-toggle", { timeout: 20000 });
  return app;
}

/** Scroll down until `sel` is drawn (rows mount as their part's list reaches them). */
async function reach(app: App, sel: string): Promise<void> {
  for (let i = 0; i < 40 && !app.shows(sel); i++) await app.scroll("id:form-scroll", 320).catch(() => {});
  await app.waitFor(sel, { timeout: 15000 });
}

/** Scroll back up until `sel` is drawn. */
async function reachUp(app: App, sel: string): Promise<void> {
  for (let i = 0; i < 40 && !app.shows(sel); i++) await app.scroll("id:form-scroll", -320).catch(() => {});
  await app.waitFor(sel, { timeout: 15000 });
}

for (const size of SIZES) {
  test(`G1 ${size.name}: 0619E item 14's whole row is absent until Item 4 = Yes; the part count follows`, async () => {
    const app = await page(size.options, { formCode: "0619E", year: 2025, period: 3, openParts: [0, 2] });
    // One money box, shut: the row — its testID, number and title — is not drawn, and not counted.
    expect(app.count("id:fp-item-2:0")).toBe(0);
    expect(app.count("id:fp-frm0619E:txtTax14")).toBe(0);
    expect(app.shows("id:fp-part-2-toggle >> text:7 items")).toBe(true);
    // Item 4 is at the top of the page (part 0): answer Yes there.
    await reach(app, "id:fp-frm0619E:optWithheld:Y");
    await app.press("id:fp-frm0619E:optWithheld:Y");
    // Scroll to where item 14 sits (the top of part 2, row 2:0 — its schema place): the row appears there.
    await reach(app, "id:fp-item-2:0");
    expect(app.count("id:fp-frm0619E:txtTax14")).toBe(1);
    expect(app.shows("id:fp-part-2-toggle >> text:8 items")).toBe(true);
    // Answer No again: it is gone again (it holds no value).
    await reachUp(app, "id:fp-frm0619E:optWithheld:N");
    await app.press("id:fp-frm0619E:optWithheld:N");
    await app.waitFor("id:fp-item-2:0", { state: "gone", timeout: 15000 });
    expect(app.count("id:fp-item-2:0")).toBe(0);
    expect(app.shows("id:fp-part-2-toggle >> text:7 items")).toBe(true);
  });

  test(`G1 ${size.name}: 0605 item 17's gated boxes open one manner pick at a time`, async () => {
    const app = await page(size.options, { formCode: "0605", year: 2025, period: 1, openParts: [1, 3] });
    // The row draws (its manner radios are never gated); the specify box starts absent.
    await reach(app, "id:fp-item-1:8");
    expect(app.count("id:fp-frm0605:txtOthersName")).toBe(0);
    // The approval pair is a row of its own (3:0, in the last part): every box of it is gated, so the
    // whole row — number and title too — is not drawn.
    expect(app.count("id:fp-item-3:0")).toBe(0);
    expect(app.count("id:fp-frm0605:itemApprovedYN:_1")).toBe(0);
    // "Others (Specify)" opens the specify box inside the same row (seven choices: a dropdown).
    await app.press("id:fp-radio-1:8-trigger");
    await app.press("text:/Others \\(Specify\\)/i");
    await app.waitFor("id:fp-frm0605:txtOthersName", { timeout: 15000 });
    expect(app.count("id:fp-frm0605:txtOthersName")).toBe(1);
    // "Preliminary/Final Assessment" opens the approval row in its own part.
    await app.press("id:fp-radio-1:8-trigger");
    await app.press("text:/Deficiency Tax/");
    await reach(app, "id:fp-item-3:0");
    expect(app.count("id:fp-frm0605:itemApprovedYN:_1")).toBe(1);
    expect(app.count("id:fp-frm0605:itemApprovedYN:_2")).toBe(1);
  });

  test(`G1 ${size.name}: 2551Q item 12's specify box follows the Yes radio`, async () => {
    const app = await page(size.options, { formCode: "2551Q", year: 2025, period: 1, openParts: [1] });
    // Item 12's radios draw; the tax-relief specify box is absent until Yes.
    await reach(app, "id:fp-item-1:6");
    expect(app.count("id:fp-frm2551Qv2018:taxTreaty_1")).toBe(1);
    expect(app.count("id:fp-frm2551Qv2018:txtTaxReliefSpecify")).toBe(0);
    await app.press("id:fp-frm2551Qv2018:taxTreaty_1");
    await app.waitFor("id:fp-frm2551Qv2018:txtTaxReliefSpecify", { timeout: 15000 });
    expect(app.count("id:fp-frm2551Qv2018:txtTaxReliefSpecify")).toBe(1);
    await app.press("id:fp-frm2551Qv2018:taxTreaty_2");
    await app.waitFor("id:fp-frm2551Qv2018:txtTaxReliefSpecify", { state: "gone", timeout: 15000 });
    expect(app.count("id:fp-frm2551Qv2018:txtTaxReliefSpecify")).toBe(0);
  });

  test(`G1 ${size.name}: 2000's number of days follows the DS106 question's Yes, and the tax due follows the days`, async () => {
    // Schedule 1's first row is DS106 (the seventh ATC of the list); item 14 is published as `probe <value>`.
    const app = await page(size.options, {
      formCode: "2000", year: 2025, period: 11, openParts: [8], probeKey: "frm2000:txtTax14",
      setup: [{ edits: { drpATCCode0: "catalog:6", "frm2000:sched1:txtTaxBase0": "1000000" } }],
    });
    const DAYS = "id:fp-frm2000:numOfDays";
    const taxDue = (amount: string) => app.waitUntil(() => app.texts().includes(`probe ${amount}`), { timeout: 15000 });
    await taxDue("7,500.00");
    await reach(app, "id:fp-ds106modYes");
    expect(app.count(DAYS)).toBe(0);
    await app.press("id:fp-ds106modYes");
    await app.waitFor(DAYS, { timeout: 15000 });
    // Blank until typed, so three digits go in as typed.
    expect(app.value(DAYS)).toBe("");
    await app.type(DAYS, "120");
    await taxDue("2,465.75");
    expect(app.value(DAYS)).toBe("120");
    // No while the box still has the keyboard: it goes with what was typed, stays away, and leaves nothing to do.
    await app.press("id:fp-ds106modNo");
    await app.waitFor(DAYS, { state: "gone", timeout: 15000 });
    await taxDue("7,500.00");
    await app.wait(1500);
    expect(app.count(DAYS)).toBe(0);
    expect(app.texts().filter((t) => /Needs the DS106 question/.test(t))).toEqual([]);
    // Yes again: the box is blank, and takes the days of the new answer.
    await app.press("id:fp-ds106modYes");
    await app.waitFor(DAYS, { timeout: 15000 });
    expect(app.value(DAYS)).toBe("");
    await app.type(DAYS, "30");
    await taxDue("616.44");
  });

  test(`G1 ${size.name}: 0619E item 14's amount goes with a No given while its box has the keyboard`, async () => {
    // Item 18, the total, is published as `probe <value>`.
    const app = await page(size.options, { formCode: "0619E", year: 2025, period: 3, openParts: [0, 2], probeKey: "frm0619E:txtTax18" });
    const AMOUNT = "id:fp-frm0619E:txtTax14";
    const answers = ["Y", "N"].map((answer) => `id:fp-frm0619E:optWithheld:${answer}`);
    await reach(app, answers[0]);
    await app.press(answers[0]);
    await app.waitFor(AMOUNT, { timeout: 15000 });
    await app.type(AMOUNT, "500");
    await app.press(answers[1]);
    await app.waitFor(AMOUNT, { state: "gone", timeout: 15000 });
    await app.wait(1500);
    expect(app.count(AMOUNT)).toBe(0);
    expect(app.texts()).toContain("probe 0.00");
    expect(app.texts().filter((t) => /^Needs /.test(t))).toEqual([]);
  });

  test(`G1 ${size.name}: 1601EQ item 31's three choices come with an over-remittance and take one tick at a time`, async () => {
    const app = await page(size.options, { formCode: "1601EQ", year: 2025, period: 1, openParts: [2] });
    const [carried, refund, certificate] = ["ifCarriedOver", "ifRefund", "ifIssueCert"].map((name) => `id:fp-frm1601EQ:${name}`);
    const choices = [carried, refund, certificate];
    const ticked = () => choices.filter((sel) => app.accessibility(sel)?.checked === "true");
    await reach(app, "id:fp-frm1601EQ:txtTax30");
    for (const sel of choices) expect(app.count(sel)).toBe(0);
    await reachUp(app, "id:fp-frm1601EQ:txtTax20");
    // Clear of the page's head, which covers a box at the top edge.
    await app.scroll("id:form-scroll", -200).catch(() => {});
    await app.type("id:fp-frm1601EQ:txtTax20", "1000");
    await app.submit("id:fp-frm1601EQ:txtTax20");
    await reach(app, certificate);
    for (const sel of choices) expect(app.enabled(sel)).toBe(true);
    expect(ticked()).toEqual([]);
    for (const sel of [refund, certificate, carried]) {
      await app.press(sel);
      await app.waitUntil(() => ticked().length === 1 && ticked()[0] === sel, { timeout: 15000 });
    }
    await app.press(carried);
    await app.waitUntil(() => ticked().length === 0, { timeout: 15000 });
  });
}
