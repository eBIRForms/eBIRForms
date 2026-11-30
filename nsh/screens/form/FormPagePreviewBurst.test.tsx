// #636: a burst of typing in a text box starts exactly one print-preview refresh, after the burst's last edit —
// not one per keystroke. The control: two edits a pause apart still start one refresh each. Counted by the
// preview's revision line under the frame (PrintDemo.tsx): the open is revision 1, every refresh adds one.
// The box is Item 17's "specify" on 2551Q Part II: a plain text box, not a profile box, not an amount box
// (#719 made amount boxes write once on leave, so they cannot show the burst).
import { expect, open, test } from "nsh/test";
import type { App } from "nsh/test";

const DEMO = "../../PrintDemo.tsx";
const START = { start: "form=2551Q/2026/3" };
const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };
const BOX = "id:fp-frm2551Qv2018:txt17Specify";

async function ready(app: App) {
  await app.waitFor("text:BIR Form 2551Q");
  await app.waitUntil(() => app.enabled("id:fp-print") && !app.shows("text:Opening…"));
  await app.press("id:fp-print");
  await app.waitFor("text:preview 2551Q: revision 1", { timeout: 20_000 });
  await app.press("id:fp-nav-2");
  await app.waitFor(BOX, { timeout: 15_000 });
}

function revision(app: App): number {
  const line = app.texts().find((t) => /^preview 2551Q: revision \d+$/.test(t)) ?? "";
  const m = /revision (\d+)/.exec(line);
  return m ? Number(m[1]) : 0;
}

/** The edit's whole cycle has settled: the flush validated and autosaved it (every preview timer of the
 * burst fires well before the autosave), so the revision now shows every refresh the burst will ever start. */
async function settled(app: App) {
  await app.waitUntil(() => app.texts().some((t) => t.includes("Unsaved changes")), { timeout: 10_000 });
  await app.waitUntil(() => app.texts().includes("✓ Saved"), { timeout: 15_000 });
}

test("desktop: a burst of quick keys in a text box starts exactly one preview refresh", async () => {
  const app = await open(DEMO, { ...DESKTOP, host: { params: START } });
  await ready(app);
  await app.clear(BOX);
  for (const ch of "abcde") await app.type(BOX, ch);
  // The one refresh has happened once the revision moves; the settled save proves no more are coming.
  await app.waitUntil(() => revision(app) >= 2, { timeout: 10_000 });
  await settled(app);
  expect(revision(app)).toBe(2);
}, 120_000);

test("desktop: two edits a pause apart still start two refreshes", async () => {
  const app = await open(DEMO, { ...DESKTOP, host: { params: START } });
  await ready(app);
  await app.type(BOX, "x");
  // The pause is the condition itself: revision 2 is the first edit's own refresh, which only lands
  // after its debounce — typing the second key before it would be a burst, not a slow pair.
  await app.waitUntil(() => revision(app) === 2, { timeout: 10_000 });
  await settled(app);
  await app.type(BOX, "y");
  await app.waitUntil(() => revision(app) === 3, { timeout: 10_000 });
  await settled(app);
  expect(revision(app)).toBe(3);
}, 120_000);
