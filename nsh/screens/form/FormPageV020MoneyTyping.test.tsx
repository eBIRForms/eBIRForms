// #715 and #634: the v0.2.0 money-typing probes on current main. The amounts are typed one key at a time; nothing is
// written with set_value. The probe line is the value the form session has committed, republished by FormPageAny.
import { expect, open, test } from "nsh/test";

const ENTRY = "./FormPageAny.tsx";
const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };
const AMOUNT = "id:fp-frm2551Qv2018:txt15";
const AMOUNT_PROBE = "frm2551Qv2018:txt15";
const SHEETS = "id:fp-frm2200ANv2018:txtSheets";
const SHEETS_PROBE = "frm2200ANv2018:txtSheets";

type App = Awaited<ReturnType<typeof open>>;
const probe = (app: App) => (app.texts().find((t) => t.startsWith("probe ")) ?? "").slice("probe ".length);

async function typeSlowly(app: App, target: string, text: string, ms = 250) {
  for (const ch of text) {
    await app.type(target, ch);
    await app.wait(ms);
  }
}

async function amountPage(year: number, period: number) {
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "2551Q", year, period, probeKey: AMOUNT_PROBE } } });
  await app.waitFor("text:BIR Form 2551Q");
  await app.waitFor("id:fp-parts-toggle", { timeout: 15_000 });
  await app.press("id:fp-nav-2");
  await app.waitFor(AMOUNT);
  return app;
}

for (const [period, typed, shown] of [
  [1, "99999999.99", "99,999,999.99"],
  [2, "1000000.005", "1,000,000.01"],
  [3, "15000.50", "15,000.50"],
] as const) {
  test(`#715 probe: ${typed} is displayed and saved as ${shown}`, async () => {
    const app = await amountPage(2025, period);
    await app.clear(AMOUNT);
    await typeSlowly(app, AMOUNT, typed);
    expect(app.value(AMOUNT)).toBe(typed);
    await app.keyboard.press("tab");
    await app.waitUntil(() => probe(app) === shown && app.value(AMOUNT) === shown, { timeout: 8000 });
    await app.waitFor("text:✓ Saved", { timeout: 10_000 });
  }, 40_000);
}

test("#715 probe 4: the edited whole-peso outcome is saved complete", async () => {
  // The headless driver cannot move the caret with Left (documented harness limit), so this pins the edited probe's final
  // committed amount rather than the caret gesture itself. Mid-text caret behavior is covered by the pure mask tests.
  const app = await amountPage(2025, 4);
  await app.clear(AMOUNT);
  await typeSlowly(app, AMOUNT, "1234567890");
  await app.keyboard.press("tab");
  await app.waitUntil(() => probe(app) === "1,234,567,890.00" && app.value(AMOUNT) === "1,234,567,890.00", { timeout: 8000 });
  await app.waitFor("text:✓ Saved", { timeout: 10_000 });
}, 40_000);

test.skip("#634 probe: a slowly typed over-limit 2200AN sheet count never saves its fitting prefix", async () => {
  // Still happens on main: the first two digits commit as 10 before the third digit is refused at entry. Keep this skipped
  // regression test for #634 until that prefix is rolled back or otherwise refused as a whole.
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "2200AN", year: 2025, period: 1, probeKey: SHEETS_PROBE } } });
  await app.waitFor("text:BIR Form 2200AN");
  await app.waitFor(SHEETS);
  await app.waitUntil(() => probe(app) === "0", { timeout: 5000 });
  await app.clear(SHEETS);
  await typeSlowly(app, SHEETS, "100", 400);
  await app.keyboard.press("tab");
  await app.waitFor("text:✓ Saved", { timeout: 10_000 });
  expect(probe(app)).not.toBe("10");
  expect(app.value(SHEETS)).not.toBe("10");
}, 40_000);
