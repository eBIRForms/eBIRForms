// #634: the v0.2 refused-typing probe on current main, copied from PR #774 and run at slow and normal typing speeds.
// The probe line is the value the form session has committed, republished by FormPageAny.
import { expect, open, test } from "nsh/test";

const ENTRY = "./FormPageAny.tsx";
const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };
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

async function sheetsPage() {
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "2200AN", year: 2025, period: 1, probeKey: SHEETS_PROBE } } });
  await app.waitFor("text:BIR Form 2200AN");
  await app.waitFor(SHEETS);
  return app;
}

for (const [speed, ms] of [
  ["slowly", 400],
  ["at normal typing speed", 0],
] as const) {
  test(`#634: an over-limit 2200AN sheet count typed ${speed} never saves its fitting prefix`, async () => {
    const app = await sheetsPage();
    await app.clear(SHEETS);
    await typeSlowly(app, SHEETS, "100", ms);
    await app.keyboard.press("tab");
    await app.wait(1000);
    expect(probe(app)).toBe("0");
    expect(app.value(SHEETS)).toBe("");
    expect(app.texts().some((t) => t.includes("Item 3: you typed 100; the return holds 0."))).toBe(true);
  }, 40_000);
}

