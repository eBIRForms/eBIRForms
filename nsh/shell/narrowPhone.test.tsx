// A narrow phone (360 points and less) and a low window: what a person reads and presses stands inside the page.
import { type App, expect, open, test } from "nsh/test";
import { warmForms } from "../bir/testing";

const PAGE_MARGIN = 16;
const phone = (width: number, height = 780) => ({ width, height, platform: "android" as const });

warmForms();

/** `selector` stands between the page's margins of a `width`-point window. */
function expectInside(app: App, selector: string, width: number): void {
  const box = app.layout(selector);
  if (!box) throw new Error(`${selector} is not on screen`);
  expect(box.x).toBeGreaterThanOrEqual(PAGE_MARGIN);
  expect(Math.round(box.x + box.width)).toBeLessThanOrEqual(width - PAGE_MARGIN);
}

test("narrow phone: a taxpayer's Copy TIN and New return stand inside the page, beside or under its two chips", async () => {
  const app = await open("../TaxpayerDemo.tsx", { ...phone(320, 640), host: { params: { start: "view=forms", tins: "test" } } });
  await app.waitFor("id:tp-header-tin-status");
  for (const id of ["tp-header-tin-status", "tp-copy-tin", "tp-new-return"]) expectInside(app, `id:${id}`, 320);
}, 30_000);

test("narrow phone: the note about a missing taxpayer type wraps inside its band", async () => {
  const app = await open("../TaxpayerDemo.tsx", { ...phone(360), host: { params: { start: "view=forms", typeUnconfirmed: true } } });
  await app.waitFor("id:tp-type-needed-banner");
  const band = app.layout("id:tp-type-needed-banner")!;
  const note = app.layout("id:tp-type-needed-banner >> text:/^The Buwiz account did not say/")!;
  expect(note.x).toBeGreaterThanOrEqual(band.x);
  expect(note.x + note.width).toBeLessThanOrEqual(band.x + band.width);
}, 30_000);

test("narrow phone: the Form library's frequencies wrap inside the page", async () => {
  const app = await open("../ShellDemo.tsx", { ...phone(360), host: { params: { start: "view=library" } } });
  await app.waitFor("id:library-freq");
  expectInside(app, "id:library-freq", 360);
}, 30_000);

test("narrow phone: New tax profile's Form 2303 choice stands inside its card", async () => {
  const app = await open("../TaxpayerDemo.tsx", { ...phone(360, 1400), host: { params: { start: "view=new_taxpayer" } } });
  await app.waitFor("id:verify-kind");
  expectInside(app, "id:verify-kind", 360);
}, 30_000);

test("narrow phone: Start a return names the taxpayer, the TIN and the branch inside its window", async () => {
  const app = await open("../ShellDemo.tsx", phone(320, 640));
  await app.waitFor("id:nb-new");
  await app.press("id:nb-new");
  await app.waitFor("id:new-return-who");
  const who = app.layout("id:new-return-who")!;
  for (const text of ["/^Juana Santos/", "000-123-453-00000", "Head office"]) {
    await app.waitFor(`id:new-return-who >> text:${text}`);
    const box = app.layout(`id:new-return-who >> text:${text}`)!;
    expect(box.x).toBeGreaterThanOrEqual(who.x);
    expect(box.x + box.width).toBeLessThanOrEqual(who.x + who.width);
  }
}, 30_000);

test("low window: Queue's question scrolls its lines, and Continue and Cancel stay on the page", async () => {
  const lines = Array.from({ length: 6 }, (_, n) => `Fact ${n + 1} is not set in the tax profile. This return can go without it.`);
  const app = await open("../screens/form/FormPageAny.tsx", {
    ...phone(360, 420),
    host: { params: { formCode: "2551Q", year: 2025, period: 1, tins: "not_activated", facts: { eopt_tier: "Micro", tax_classification: "SelfEmployed" }, queueWarns: lines } },
  });
  await app.waitFor("text:BIR Form 2551Q");
  await app.press("id:fp-queue");
  await app.waitFor("id:queue-confirm >> text:Queue this return?");
  expect(app.shows("id:queue-warn-0")).toBe(true);
  for (const id of ["queue-continue", "queue-cancel"]) {
    const box = app.layout(`id:${id}`);
    if (!box) throw new Error(`${id} is not on screen`);
    expect(box.clipped).toBe(false);
    expect(box.y + box.height).toBeLessThanOrEqual(420 - PAGE_MARGIN);
  }
  await app.scroll("id:queue-warns", 600);
  await app.waitFor("id:queue-warn-5");
}, 60_000);
