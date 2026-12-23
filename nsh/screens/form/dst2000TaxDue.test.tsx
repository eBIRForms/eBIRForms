// 2000 Schedule 1 by hand: the tax due is the filer's to type for ATC DS010, the form's own that the filer may type over for six
// ATCs, and the form's alone for every other ATC, so the box opens and shuts with the row's ATC while its drawer stands.
import { type App, expect, open, test } from "nsh/test";
import { warmForms } from "../../bir/testing";

warmForms();

const TABLE = "fp-table-drpATCCode0";
const ROW = "id:fp-row-drpATCCode0-0";
const ATC = "id:fp-drpATCCode0-trigger";
const BASE = "id:fp-frm2000:sched1:txtTaxBase0";
const DUE = "id:fp-frm2000:sched1:txtTaxDue0";

/** The month's return with the drawer of Schedule 1's first row open. */
async function firstRow(period: number) {
  // Item 14, the total of Schedule 1, is published as `probe <value>`.
  const params = { formCode: "2000", year: 2025, period, mode: "return", probeKey: "frm2000:txtTax14", openParts: [4] };
  const app: App = await open("./FormPageAny.tsx", { width: 1440, height: 900, platform: "macos" as const, host: { params } });
  const typed = () => typeof app.value(DUE) === "string";
  const probe = () => (app.texts().find((t) => t.startsWith("probe ")) ?? "").slice("probe ".length);
  const choose = async (code: string) => {
    await app.press(ATC);
    await app.waitFor(`text:/^${code}/`, { timeout: 10_000 });
    await app.press(`text:/^${code}/`);
  };
  await app.waitFor("text:BIR Form 2000");
  for (let i = 0; i < 30 && !app.shows(`id:${TABLE}-add`); i++) await app.scroll("id:form-scroll", 400).catch(() => {});
  await app.press(`id:${TABLE}-add`);
  await app.waitFor(ATC, { timeout: 10_000 });
  // No ATC yet: the form's own amount.
  expect(typed()).toBe(false);
  return { app, typed, probe, choose };
}

test("2000: DS010 takes a typed tax due, and another ATC works it out again", async () => {
  const { app, typed, probe, choose } = await firstRow(11);

  await choose("DS010");
  await app.waitUntil(typed, { timeout: 10_000 });
  await app.type(BASE, "5000");
  await app.type(DUE, "1234.50");
  await app.press(`id:${TABLE}-done`);
  await app.waitFor("text:✓ Saved", { timeout: 15_000 });
  await app.waitUntil(() => probe() === "1,234.50", { timeout: 10_000 });
  expect(app.texts()).toContain("DS010 · 5,000.00 · 1,234.50");

  await app.press(ROW);
  await app.waitUntil(typed, { timeout: 10_000 });
  await choose("DS102");
  await app.waitUntil(() => !typed(), { timeout: 10_000 });
  await app.waitUntil(() => app.texts().includes("37.50"), { timeout: 10_000 });
  await app.press(`id:${TABLE}-done`);
  await app.waitUntil(() => probe() === "37.50", { timeout: 10_000 });
}, 60_000);

test("2000: DS103's worked-out tax due is typed over, kept with its row, and worked out again when the box is emptied", async () => {
  const WORKED_OUT = "BIR's program takes 75% of the tax base. The guide on the form says “Same tax rate on similar instrument”. If your tax is different, type it over this amount.";
  const TYPED = "You typed this amount. Clear it and the form works the tax out again.";
  const { app, typed, probe, choose } = await firstRow(10);
  const says = (line: string) => app.texts().includes(line);

  // The amount is there, in a box that takes typing, with what it is under it.
  await choose("DS103");
  await app.waitUntil(typed, { timeout: 10_000 });
  await app.type(BASE, "5000");
  await app.submit(BASE);
  await app.waitUntil(() => app.value(DUE) === "3,750.00", { timeout: 10_000 });
  await app.waitUntil(() => says(WORKED_OUT), { timeout: 10_000 });

  await app.clear(DUE);
  await app.type(DUE, "37.50");
  await app.press(`id:${TABLE}-done`);
  await app.waitFor("text:✓ Saved", { timeout: 15_000 });
  await app.waitUntil(() => probe() === "37.50", { timeout: 10_000 });
  expect(app.texts()).toContain("DS103 · 5,000.00 · 75% · 37.50");

  // Opened again, the row says whose amount it is.
  await app.press(ROW);
  await app.waitUntil(typed, { timeout: 10_000 });
  expect(app.value(DUE)).toBe("37.50");
  await app.waitUntil(() => says(TYPED), { timeout: 10_000 });
  expect(says(WORKED_OUT)).toBe(false);

  // Emptied, the box shows the form's own amount, and no line says that anything else was typed.
  await app.clear(DUE);
  await app.submit(DUE);
  await app.waitUntil(() => app.value(DUE) === "3,750.00", { timeout: 10_000 });
  await app.waitUntil(() => says(WORKED_OUT), { timeout: 10_000 });
  expect(app.texts().some((t) => t.includes("you typed"))).toBe(false);
  await app.press(`id:${TABLE}-done`);
  await app.waitUntil(() => probe() === "3,750.00", { timeout: 10_000 });
}, 60_000);
