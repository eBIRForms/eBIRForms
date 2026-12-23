// Pictures of 2000's rows and of the boxes another answer opens, wide in light and dark: five rows in each of Schedules 1 to 4 with Add row, a
// full schedule and one that holds more rows than the page shows, DS106's number of days, DS010's typed tax due, 1601EQ's three choices for an
// over-remittance, 1600WP's amount that waits for its row's ATC, and 2550M's Schedule 5. Made-up figures of the demo taxpayer (Rows2000Shot.tsx).
import { expect, open, test, type App } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

const SCHEDULES = ["drpATCCode0", "frm2000:sched2:txtPaymentDate0", "frm2000:sched3:txtPaymentDate0", "frm2000:sched4:txtRCOCode0"];
const [FIRST] = SCHEDULES;
const WIDE = LOOKS.filter((look) => look.name.startsWith("wide"));

async function page(look: (typeof LOOKS)[number], params: Record<string, unknown>): Promise<App> {
  const app = await open("../Rows2000Shot.tsx", { ...look, host: { params } });
  await app.setViewport(look.width, look.height);
  await app.waitFor("id:form-scroll", { timeout: 60_000 });
  return app;
}

/** Scrolls until `id` is drawn, a little further so it clears the page's edge, and lets the page come to rest. */
async function reach(app: App, id: string): Promise<void> {
  for (let i = 0; i < 80 && !app.shows(`id:${id}`); i++) await app.scroll("id:form-scroll", 300).catch(() => {});
  await app.waitFor(`id:${id}`, { timeout: 20_000 });
  await app.scroll("id:form-scroll", 160).catch(() => {});
  await app.wait(600);
}

for (const look of WIDE) {
  const shot = (app: App, step: string) => shoot(app, `rows2000-${look.name}-${step}`);

  test(`five rows in each schedule, ${look.name}`, async () => {
    const app = await page(look, { rows: 5, open: SCHEDULES });
    for (const [n, first] of SCHEDULES.entries()) {
      await reach(app, `fp-table-${first}-add`);
      expect(app.count(`id:fp-row-${first}-4`)).toBe(1);
      expect(app.count(`id:fp-row-${first}-5`)).toBe(0);
      await shot(app, `schedule${n + 1}-five-rows`);
    }
  }, 240_000);

  test(`a full schedule, ${look.name}`, async () => {
    const app = await page(look, { rows: 14, open: [FIRST] });
    await reach(app, `fp-row-${FIRST}-13`);
    expect(app.count(`id:fp-table-${FIRST}-add`)).toBe(0);
    await shot(app, "schedule1-full");
  }, 240_000);

  test(`17 rows, ${look.name}`, async () => {
    const app = await page(look, { rows: 17, open: [FIRST] });
    await reach(app, `fp-held-rows-${FIRST}`);
    expect(app.texts()).toContain("This return holds 3 more rows than the page shows. They count in the total.");
    await shot(app, "schedule1-17-rows");
  }, 240_000);

  test(`DS106's number of days, ${look.name}`, async () => {
    const DAYS = "id:fp-frm2000:numOfDays";
    const app = await page(look, { edits: { drpATCCode0: "catalog:6", "frm2000:sched1:txtTaxBase0": "1000000" }, open: [FIRST, "ds106modYes"] });
    await reach(app, "fp-ds106modYes");
    expect(app.count(DAYS)).toBe(0);
    await app.press("id:fp-ds106modYes");
    await app.waitFor(DAYS, { timeout: 20_000 });
    await app.type(DAYS, "120");
    await app.wait(1500);
    await shot(app, "ds106-yes");
    await app.press("id:fp-ds106modNo");
    await app.waitFor(DAYS, { state: "gone", timeout: 20_000 });
    await app.wait(600);
    await shot(app, "ds106-no");
  }, 240_000);

  test(`DS010's tax due, ${look.name}`, async () => {
    const app = await page(look, {
      edits: {
        drpATCCode0: "catalog:0", "frm2000:sched1:txtTaxBase0": "5000", "frm2000:sched1:txtTaxDue0": "1234.50",
        drpATCCode1: "catalog:2", "frm2000:sched1:txtTaxBase1": "5000",
      },
      open: [FIRST],
    });
    await reach(app, `fp-row-${FIRST}-0`);
    await app.press(`id:fp-row-${FIRST}-0`);
    await app.waitFor("id:fp-frm2000:sched1:txtTaxDue0", { timeout: 20_000 });
    await app.wait(800);
    expect(app.value("id:fp-frm2000:sched1:txtTaxDue0")).toBe("1,234.50");
    await shot(app, "ds010-tax-due");
  }, 240_000);

  test(`1601EQ's choices for an over-remittance, ${look.name}`, async () => {
    const app = await page(look, { code: "1601EQ", period: 1, edits: { "frm1601EQ:txtTax20": "1000" }, open: ["frm1601EQ:ifRefund"] });
    await reach(app, "fp-frm1601EQ:ifIssueCert");
    await app.press("id:fp-frm1601EQ:ifRefund");
    await app.waitUntil(() => app.accessibility("id:fp-frm1601EQ:ifRefund")?.checked === "true", { timeout: 20_000 });
    await app.wait(600);
    await shot(app, "1601eq-over-remittance");
  }, 240_000);

  test(`1600WP's amount before its ATC, ${look.name}`, async () => {
    const TABLE = "fp-table-frm1600WP:txtAtcCode1";
    const app = await page(look, {
      code: "1600WP",
      period: 1,
      edits: { "frm1600WP:AnyTaxHeld_1": "true", "frm1600WP:CategoryAgent_P": "true" },
      open: ["frm1600WP:txtAtcCode1"],
    });
    await reach(app, `${TABLE}-add`);
    await app.press(`id:${TABLE}-add`);
    await app.waitFor("id:fp-frm1600WP:txtTaxBase1", { timeout: 20_000 });
    await app.type("id:fp-frm1600WP:txtTaxBase1", "1000");
    await app.press(`id:${TABLE}-done`);
    await app.waitFor("text:Choose this row's ATC first.", { timeout: 20_000 });
    await app.wait(600);
    await shot(app, "1600wp-atc-first");
  }, 240_000);

  test(`2550M's Schedule 5, ${look.name}`, async () => {
    const DIRECT = "id:fp-txtinputtaxSched5";
    const app = await page(look, {
      code: "2550M",
      period: 1,
      edits: { "frm2550m:txtTax13A": "250000.01", "frm2550m:txtTax14": "40000", "frm2550m:txtTax15": "12345.67", "frm2550m:txtTax18E": "20000" },
      open: ["txtinputtaxSched5"],
    });
    await reach(app, "fp-txtAmountInputnotDirectSched5");
    await app.type(DIRECT, "100");
    await app.type("id:fp-txtAmountInputnotDirectSched5", "300");
    await app.waitUntil(() => app.texts().some((text) => text.includes("112.25")), { timeout: 20_000 });
    await app.wait(600);
    await shot(app, "2550m-schedule5");
  }, 240_000);
}
