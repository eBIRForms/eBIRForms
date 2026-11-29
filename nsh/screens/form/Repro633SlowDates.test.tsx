// Scratch reproduction for issue #633 on main; not part of the branch.
import { expect, open, test, type App } from "nsh/test";
import { warmForms } from "../../bir/testing";

warmForms();

const ENTRY = "./FormPageAny.tsx";
const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };
const probe = (app: App) => (app.texts().find((t) => t.startsWith("probe ")) ?? "").slice("probe ".length);

async function typeSlowly(app: App, box: string, text: string) {
  await app.clear(box);
  for (const ch of text) {
    await app.type(box, ch);
    await app.wait(450);
  }
  await app.keyboard.press("tab");
  await app.wait(1400);
}

test("repro633 date box keeps the parsed prefix", async () => {
  const key = "frm0605:txtDueDateMonth";
  const box = `id:fp-${key}#date`;
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "0605", year: 2026, period: 1, mode: "return", probeKey: key } } });
  await app.waitFor(box, { timeout: 15000 });
  await typeSlowly(app, box, "2026-02-399");
  const value = app.value(box) ?? "";
  const held = probe(app);
  const messages = app.texts().filter((t) => t.includes("Item 4") || t.includes("type the date") || t.includes("date"));
  console.log(`REPRO633 date value=${JSON.stringify(value)} held=${JSON.stringify(held)} messages=${JSON.stringify(messages)}`);
  expect(held).toBe("");
}, 30_000);

test("repro633 profile-ask date box keeps the parsed prefix", async () => {
  const key = "frm1701:txtPg1I10BirthDate";
  const box = `id:fp-${key}`;
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "1701", year: 2026, period: 0, mode: "return", probeKey: key, openParts: [1] } } });
  await app.waitFor("text:BIR Form 1701", { timeout: 20000 });
  for (let i = 0; i < 18 && !app.shows(box); i++) await app.scroll("id:form-scroll", 300).catch(() => {});
  await app.waitFor(box, { timeout: 15000 });
  await typeSlowly(app, box, "1988-08-399");
  const value = app.value(box) ?? "";
  const held = probe(app);
  const messages = app.texts().filter((t) => t.includes("birth") || t.includes("date") || t.includes("profile"));
  console.log(`REPRO633 profile value=${JSON.stringify(value)} held=${JSON.stringify(held)} messages=${JSON.stringify(messages)}`);
  expect(held).toBe("");
}, 40_000);
