// #682: a money box on a form page writes once when it is left, not on every key. While the box has the keys the return
// is unchanged; the leave (Tab, Enter, a click elsewhere, the page's own forced leave before Check or Queue) writes one
// value. The probe is the session's committed value of txt15, republished by the fixture every 100 ms.
import { expect, open, test } from "nsh/test";

const ENTRY = "./FormPageAny.tsx";
const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };
const BOX = "id:fp-frm2551Qv2018:txt15";
const PROBE = "frm2551Qv2018:txt15";

async function page(year: number, period: number, extra: Record<string, unknown> = {}, manualClock = false) {
  const app = await open(ENTRY, { ...DESKTOP, ...(manualClock ? { clock: {} } : {}), host: { params: { formCode: "2551Q", year, period, probeKey: PROBE, ...extra } } });
  await app.waitFor("text:BIR Form 2551Q");
  await app.press("id:fp-nav-2");
  await app.waitFor(BOX);
  return app;
}

const probe = (app: Awaited<ReturnType<typeof page>>) => (app.texts().find((t) => t.startsWith("probe ")) ?? "").slice("probe ".length);
const probeSamples = (app: Awaited<ReturnType<typeof page>>) => Number((app.texts().find((t) => t.startsWith("probe-samples ")) ?? "").slice("probe-samples ".length) || 0);

/** Types `text` one key at a time, `ms` apart, as a filer does. */
async function typeSlowly(app: Awaited<ReturnType<typeof page>>, target: string, text: string, ms: number) {
  for (const ch of text) {
    await app.type(target, ch);
    await app.wait(ms);
  }
}

test("(1) slow typing 400 ms apart writes nothing while the box has the keys; the leave writes 1,234.56 once", async () => {
  const app = await page(2025, 1);
  await app.clear(BOX);
  await app.submit(BOX);
  await app.waitUntil(() => probe(app) !== "1,234.56", { timeout: 5000 }).catch(() => {});
  const before = probe(app);
  await typeSlowly(app, BOX, "1234", 400);
  // 1.6 s of typing: long past every flush. Under a write-on-every-key design the return already holds a prefix amount.
  expect(probe(app)).toBe(before);
  await typeSlowly(app, BOX, ".56", 400);
  expect(probe(app)).toBe(before);
  await app.keyboard.press("tab");
  await app.waitUntil(() => probe(app) === "1,234.56", { timeout: 5000 });
}, 40_000);

test("(2) a burst of 500.25 in one type reads 500.25 in the return after the leave", async () => {
  const app = await page(2025, 2);
  await app.clear(BOX);
  await app.type(BOX, "500.25");
  await app.keyboard.press("tab");
  await app.waitUntil(() => probe(app) === "500.25", { timeout: 5000 });
}, 30_000);

test("(3) appends 5 at the end of a filled box (app.type does not click), leaves, and keeps today's reading (board step 27 undecided)", async () => {
  const app = await page(2025, 3, { edits: { "frm2551Qv2018:txt15": "1234.56" }, observeLeave: true }, true);
  await app.waitUntil(() => app.value(BOX) === "1,234.56", { timeout: 5000 });
  await app.type(BOX, "5");
  await app.keyboard.press("tab");
  await app.waitUntil(() => app.texts().includes("Unsaved changes"), { timeout: 5000 });
  await app.waitUntil(() => probe(app) === "1,234.57", { timeout: 5000 });
  await app.waitFor("text:✓ Saved", { timeout: 5000 });
  const savedAt = probeSamples(app);
  await app.waitUntil(() => probeSamples(app) >= savedAt + 1, { timeout: 5000 });
  const firstAfterSave = probe(app);
  await app.waitUntil(() => probeSamples(app) >= savedAt + 2, { timeout: 5000 });
  const secondAfterSave = probe(app);
  // TODAY's result, pinned as the official program's until board step 27 decides (A or B). This test documents, not judges.
  expect([firstAfterSave, secondAfterSave]).toEqual(["1,234.57", "1,234.57"]);
}, 30_000);

test("(4) Check and Queue pressed while the box still has the keys see the typed value", async () => {
  const app = await page(2025, 4);
  await app.clear(BOX);
  await app.type(BOX, "500.25");
  // No leave: Check itself must take the keys out of the box first, so the value it judges is the typed one.
  await app.press("id:fp-check");
  await app.waitUntil(() => probe(app) === "500.25", { timeout: 5000 });
  await app.clear(BOX);
  await app.type(BOX, "750");
  await app.press("id:fp-queue");
  await app.waitUntil(() => probe(app) === "750.00", { timeout: 5000 });
  // The host's own checks spoke (the demo profile is incomplete): Queue went past the page with the typed amount in the return.
  await app.waitUntil(() => app.texts().some((x) => /is not set in the tax profile/.test(x)), { timeout: 8000 });
}, 40_000);

test("(5) a refused 20-digit amount writes nothing while typing; on leave the box shows what the return holds and the sentence names what was typed", async () => {
  const app = await page(2024, 1);
  await app.clear(BOX);
  await app.submit(BOX);
  await app.wait(600);
  const before = probe(app);
  await typeSlowly(app, BOX, "12345678901234567890", 150);
  // Nearly 3 s of typing past the official 12-digit limit: nothing of it is in the return yet.
  expect(probe(app)).toBe(before);
  await app.keyboard.press("tab");
  await app.waitUntil(() => app.texts().some((t) => t.includes("you typed")), { timeout: 5000 });
  const stored = probe(app);
  expect(app.value(BOX)).toBe(stored === "0.00" ? "" : stored);
  const note = app.texts().find((t) => t.includes("you typed")) ?? "";
  expect(note.startsWith("Item 15: you typed 12,345,678,901,234,567,890.00; the return holds ")).toBe(true);
}, 40_000);

test("(6) Form 1800 Item 28 reports three typed centavo digits unrounded, so the host refuses them as on main", async () => {
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "1800", year: 2025, period: 1 } } });
  await app.waitFor("text:BIR Form 1800");
  await app.press("id:fp-nav-4");
  const box = "id:fp-frm1800v2018:txtDeductionAmount28";
  for (let i = 0; i < 20 && !app.shows(box); i++) await app.scroll("id:form-scroll", 700).catch(() => {});
  await app.waitFor(box, { timeout: 10_000 });
  await app.paste(box, { text: "100.500" });
  await app.keyboard.press("tab");
  await app.waitFor("text:/Item 28 is not an amount: enter pesos and centavos below 1,000,000,000,000/", { timeout: 10_000 });
}, 30_000);

test("(7) 2550Q Item 33 blank under the keys keeps the input taxes of Schedule 2 for the next amount; Check pressed on the blank clears them", async () => {
  const shared = "frm2550qv2024:sched2AmountInputTax";
  const box = "id:fp-frm2550qv2024:exemptSales";
  const setup = [{ edits: { "frm2550qv2024:exemptSales": "8888" } }, { edits: { [shared]: "1111" } }];
  const app = await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "2550Q", year: 2025, period: 1, probeKey: shared, setup } } });
  await app.waitFor("text:BIR Form 2550Q");
  await app.press("id:fp-nav-4");
  await app.waitFor(box);
  await app.waitUntil(() => probe(app) === "1,111.00", { timeout: 10_000 });
  await app.clear(box);
  await app.wait(1000);
  expect(app.value(box)).toBe("");
  expect(probe(app)).toBe("1,111.00");
  await app.type(box, "9000");
  await app.keyboard.press("tab");
  await app.waitUntil(() => app.value(box) === "9,000.00", { timeout: 5000 });
  await app.wait(600);
  expect(probe(app)).toBe("1,111.00");
  await app.clear(box);
  await app.press("id:fp-check");
  await app.waitUntil(() => probe(app) === "0.00", { timeout: 5000 });
}, 40_000);
