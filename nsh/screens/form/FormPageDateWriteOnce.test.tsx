// Desktop date boxes write once when left (#633): slow typing never commits a parseable prefix, a refused
// final text rolls back to what the box held when focus began, and an accepted date commits on the same leave.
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
}

async function leave(app: App) {
  await app.keyboard.press("tab");
  await app.wait(1400);
}

async function open0605(probeKey = "frm0605:txtDueDateMonth") {
  const box = `id:fp-frm0605:txtDueDateMonth#date`;
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "0605", year: 2026, period: 1, mode: "return", probeKey } } });
  await app.waitFor(box, { timeout: 15000 });
  return { app, box };
}

async function open1701() {
  const key = "frm1701:txtPg1I10BirthDate";
  const box = `id:fp-${key}`;
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "1701", year: 2026, period: 0, mode: "return", probeKey: key, openParts: [1] } } });
  await app.waitFor("text:BIR Form 1701", { timeout: 20000 });
  for (let i = 0; i < 18 && !app.shows(box); i++) await app.scroll("id:form-scroll", 300).catch(() => {});
  await app.waitFor(box, { timeout: 15000 });
  return { app, box };
}

test("a refused slowly typed date rolls back the 0605 date box and never keeps its parsed prefix", async () => {
  const { app, box } = await open0605();
  await typeSlowly(app, box, "2026-02-399");
  await leave(app);
  expect(probe(app)).toBe("");
  expect(app.value(box)).toBe("");
  expect(app.texts().some((t) => t.includes("Item 4: type the date as MM/DD/YYYY"))).toBe(true);
}, 30_000);

test("a refused slowly typed date rolls back the 1701 profile-backed date box and never keeps its parsed prefix", async () => {
  const { app, box } = await open1701();
  await typeSlowly(app, box, "1988-08-399");
  await leave(app);
  expect(probe(app)).toBe("");
  expect(app.value(box)).toBe("");
  expect(app.texts().some((t) => t.includes("Item 10: type the date as MM/DD/YYYY"))).toBe(true);
}, 40_000);

test("an accepted 0605 date is held locally while typed and commits once when left", async () => {
  const { app, box } = await open0605();
  await typeSlowly(app, box, "02/03/2026");
  expect(probe(app)).toBe("");
  await leave(app);
  expect(probe(app)).toBe("02");
  expect(app.value(box)).toBe("February 3, 2026");
}, 30_000);

test("an accepted 1701 profile-backed date is held locally while typed and commits once when left", async () => {
  const { app, box } = await open1701();
  await typeSlowly(app, box, "08/03/1988");
  expect(probe(app)).toBe("");
  await leave(app);
  expect(probe(app)).toBe("08/03/1988");
  expect(app.value(box)).toBe("August 3, 1988");
}, 40_000);
