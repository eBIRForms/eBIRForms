// The split-box 0605 date is one write-once gesture: a refused final text keeps no parsed prefix in any part.
import { expect, open, test, type App } from "nsh/test";
import { warmForms } from "../../bir/testing";
warmForms();
const ENTRY = "./FormPageAny.tsx";
const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };
const probe = (app: App) => (app.texts().find((t) => t.startsWith("probe ")) ?? "").slice("probe ".length);
async function run(probeKey: string) {
  const box = "id:fp-frm0605:txtDueDateMonth#date";
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "0605", year: 2026, period: 1, mode: "return", probeKey } } });
  await app.waitFor(box, { timeout: 15000 });
  for (const ch of "2026-02-399") { await app.type(box, ch); await app.wait(450); }
  await app.keyboard.press("tab"); await app.wait(1200);
  expect(probe(app)).toBe("");
}
test("a refused slowly typed date keeps no parsed prefix in the day part", async () => { await run("frm0605:txtDueDateDay"); }, 30000);
test("a refused slowly typed date keeps no parsed prefix in the year part", async () => { await run("frm0605:txtDueDateYear"); }, 30000);
