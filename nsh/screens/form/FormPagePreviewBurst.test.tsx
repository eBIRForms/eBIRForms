// #636: a burst of typing in a text box starts exactly one print-preview refresh, after the burst's last edit —
// not one per keystroke. The control: two edits a pause apart still start one refresh each. Counted by the
// preview's revision line under the frame (PrintDemo.tsx): revisions are process-global, and every refresh moves forward.
// The box is Item 17's "specify" on 2551Q Part II: a plain text box, not a profile box, not an amount box
// (#719 made amount boxes write once on leave, so they cannot show the burst).
import { expect, open, test } from "nsh/test";
import type { App } from "nsh/test";

const DEMO = "../../PrintDemo.tsx";
const START = { start: "form=2551Q/2026/3" };
const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };
const BOX = "id:fp-frm2551Qv2018:txt17Specify";

function revision(app: App): number {
  const line = app.texts().find((t) => /^preview 2551Q: revision \d+$/.test(t)) ?? "";
  const m = /revision (\d+)/.exec(line);
  return m ? Number(m[1]) : 0;
}

async function waitRevision(app: App, after = 0): Promise<number> {
  await app.waitUntil(() => revision(app) > after, { timeout: 20_000 });
  return revision(app);
}

async function ready(app: App): Promise<number> {
  await app.waitFor("text:BIR Form 2551Q");
  await app.waitUntil(() => app.enabled("id:fp-print") && !app.shows("text:Opening…"));
  await app.press("id:fp-print");
  const first = await waitRevision(app);
  await app.press("id:fp-nav-2");
  await app.waitFor(BOX, { timeout: 15_000 });
  return first;
}

/** The edit's whole cycle has settled: the revision shows the edit's own refresh AND the autosave of it
 * has landed — every preview timer of the burst fires well before the autosave, so the revision now shows
 * every refresh the burst will ever start. Watching only the end state (never the passing "Unsaved changes",
 * which a fast autosave can skip past before the watcher is looking). */
async function settled(app: App, rev: number) {
  await app.waitUntil(() => revision(app) >= rev && app.texts().includes("✓ Saved"), { timeout: 15_000 });
}

test("desktop: a burst of quick keys in a text box starts exactly one preview refresh", async () => {
  // A manual clock: the keys are quick in the app's time however long a busy machine takes for each step.
  const app = await open(DEMO, { ...DESKTOP, clock: {}, host: { params: START } });
  const first = await ready(app);
  await app.clear(BOX);
  for (const ch of "abcde") await app.type(BOX, ch);
  // The settled save of the edit proves no more refreshes are coming.
  await settled(app, first + 1);
  expect(revision(app)).toBe(first + 1);
}, 120_000);

test("desktop: two edits a pause apart still start two refreshes", async () => {
  const app = await open(DEMO, { ...DESKTOP, host: { params: START } });
  const first = await ready(app);
  await app.type(BOX, "x");
  // The pause is the condition itself: the next revision is the first edit's own refresh, which only lands
  // after its debounce — typing the second key before it would be a burst, not a slow pair.
  await settled(app, first + 1);
  await app.type(BOX, "y");
  await settled(app, first + 2);
  expect(revision(app)).toBe(first + 2);
}, 120_000);
