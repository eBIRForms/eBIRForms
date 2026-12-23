// The other apps' screens this app opens and waits for (shell/ownScreens.ts), over the real shell and a PIN lock: every entry is
// walked through, whichever they are, so a new one is held to the same rule. AuthDemo keeps each open until the test answers.
import { type App, expect, open, test } from "nsh/test";
import { OWN_SCREEN_LIMIT_MS } from "../lib/ownScreen";

const ENTRY = "../AuthDemo.tsx";
const PHONE = { width: 390, height: 844, platform: "android" as const, clock: {} };
const PARAMS = { demo: true, years: true, mode: "solo", firstRun: false, gate: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerPin: "1234", readout: true, ownScreens: true };
const TYPED = "Sample Owner";

/** The app unlocked on New tax profile, with a name typed there. */
async function typing(system: Record<string, unknown> = PHONE): Promise<App> {
  const app = await open(ENTRY, { ...system, host: { params: { ...PARAMS, start: "view=new_taxpayer" } } });
  await typeName(app);
  return app;
}
async function typeName(app: App): Promise<void> {
  await app.waitFor("id:new-tp-name", { timeout: 15_000 });
  await app.type("id:new-tp-name", TYPED);
}
/** Every entry of ownScreens.ts, as AuthDemo lists them. */
function names(app: App): string[] {
  const line = app.texts().find((t) => t.startsWith("own screens: "));
  if (!line) throw new Error("AuthDemo lists no entry of ownScreens.ts");
  return line.slice("own screens: ".length).split(" ");
}
const result = (app: App) => app.texts().find((t) => t.startsWith("own screen: "))?.slice("own screen: ".length);
const locks = (app: App) => (app.texts().find((t) => t.startsWith("calls:")) ?? "").split(/[ ,]/).filter((call) => call === "lock_now").length;
const covered = (app: App) => app.shows("id:app-switcher-cover");

async function ask(app: App, name: string): Promise<void> {
  await app.host.send("own-screen-open", name);
  expect(result(app)).toBe(`${name} open`);
}
const answer = (app: App, how: "picked" | "cancelled") => app.host.send("own-screen", how);
async function goes(app: App, ...states: ("active" | "inactive" | "background")[]): Promise<void> {
  for (const state of states) await app.setLifecycle(state);
}
function expectAsLeft(app: App): void {
  expect(covered(app)).toBe(false);
  expect(app.shows("id:owner-lock-page")).toBe(false);
  expect(app.value("id:new-tp-name")).toBe(TYPED);
}
async function expectLocked(app: App): Promise<void> {
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:new-tp-name")).toBe(false);
}
async function unlock(app: App): Promise<void> {
  await app.type("id:owner-lock-pin", "1234");
  await typeName(app);
}

test("Android: every screen the app opened itself comes back to the page as it was left, once, and only with its answer", async () => {
  const app = await typing();
  for (const name of names(app)) {
    // Out, and back before the answer: the cover stays until the answer is known.
    let before = locks(app);
    await ask(app, name);
    await goes(app, "inactive", "background", "inactive");
    expect(covered(app)).toBe(true);
    await goes(app, "active");
    expect(covered(app)).toBe(true);
    // The back button is not for the page under the cover.
    await app.back();
    expect(covered(app)).toBe(true);
    await answer(app, "picked");
    expect(result(app)).toBe(`${name} picked`);
    expectAsLeft(app);
    expect(locks(app)).toBe(before);

    // Cancelled, and known before the app is in front again: no cover after it.
    await ask(app, name);
    await goes(app, "inactive", "background", "inactive");
    await answer(app, "cancelled");
    expect(covered(app)).toBe(true);
    await goes(app, "active");
    expect(result(app)).toBe(`${name} dismissed`);
    expectAsLeft(app);
    expect(locks(app)).toBe(before);

    // The answer used the request up: the next way out locks, as it always does.
    await goes(app, "inactive", "background");
    expect(locks(app)).toBe(before + 1);
    await goes(app, "inactive", "active");
    await expectLocked(app);
    await unlock(app);

    // No answer, and the person leaves again: locked at once. What arrives later changes nothing.
    before = locks(app);
    await ask(app, name);
    await goes(app, "inactive", "background", "inactive", "active", "inactive");
    expect(locks(app)).toBe(before);
    await goes(app, "background");
    expect(locks(app)).toBe(before + 1);
    expect(result(app)).toBe(`${name} dismissed`);
    await answer(app, "picked");
    expect(result(app)).toBe(`${name} dismissed`);
    await goes(app, "inactive", "active");
    await expectLocked(app);
    expect(covered(app)).toBe(false);
    await unlock(app);
  }
}, 120_000);

test("Android: a request lasts three minutes, under the other app and under the cover", async () => {
  const app = await typing();
  for (const name of names(app)) {
    // Still in the other app when the time is up: the app locks there, and the photo or file taken after it is not used.
    let before = locks(app);
    await ask(app, name);
    await goes(app, "inactive", "background");
    await app.clock!.fastForward(OWN_SCREEN_LIMIT_MS - 1000);
    expect(locks(app)).toBe(before);
    await app.clock!.fastForward(1000);
    expect(locks(app)).toBe(before + 1);
    await goes(app, "inactive");
    await answer(app, "picked");
    await goes(app, "active");
    expect(result(app)).toBe(`${name} dismissed`);
    await expectLocked(app);
    await unlock(app);

    // Back in time, but no answer comes: the cover ends in the lock, never in the page.
    before = locks(app);
    await ask(app, name);
    await goes(app, "inactive", "background", "inactive", "active");
    await app.clock!.fastForward(OWN_SCREEN_LIMIT_MS - 1000);
    expect(covered(app)).toBe(true);
    expect(locks(app)).toBe(before);
    await app.clock!.fastForward(1000);
    expect(locks(app)).toBe(before + 1);
    expect(covered(app)).toBe(false);
    await expectLocked(app);
    await unlock(app);
  }
}, 120_000);

/** To the other app and back; the answer comes once the app is in front again. */
async function outAndBack(app: App, how: "picked" | "cancelled"): Promise<void> {
  await goes(app, "inactive", "background", "inactive", "active");
  expect(covered(app)).toBe(true);
  await answer(app, how);
  expect(covered(app)).toBe(false);
  expect(app.shows("id:owner-lock-page")).toBe(false);
}

test("Android: New tax profile keeps what was typed and shows the photo; without one it asks for it again", async () => {
  const app = await typing();
  await app.press("id:verify-tile-tin_id-add");
  await outAndBack(app, "cancelled");
  expectAsLeft(app);
  await app.press("id:verify-tile-tin_id-add");
  await outAndBack(app, "picked");
  await app.waitFor("id:verify-tile-tin_id-remove");
  expectAsLeft(app);
}, 60_000);

test("Android: Import, and the import from the old program, say on their page what they found", async () => {
  const app = await open(ENTRY, { ...PHONE, host: { params: { ...PARAMS, start: "view=settings" } } });
  await app.waitFor("id:settings-nav-transfer", { timeout: 15_000 });
  await app.press("id:settings-nav-transfer");
  await app.waitFor("id:settings-import-btn");
  await app.press("id:settings-import-btn");
  await app.press("id:settings-import-confirm-restore");
  await outAndBack(app, "picked");
  await app.waitFor("text:Restored 3 items from the backup.");
  await app.press("id:settings-ebir-choose");
  await outAndBack(app, "picked");
  await app.waitFor("id:settings-ebir-review");
}, 60_000);

test("Android: a lock by any other way ends the request under the other app, and its answer comes too late", async () => {
  const app = await typing();
  for (const name of names(app)) {
    const before = locks(app);
    await ask(app, name);
    await goes(app, "inactive", "background");
    await app.wake();
    expect(locks(app)).toBe(before + 1);
    expect(result(app)).toBe(`${name} dismissed`);
    await answer(app, "picked");
    await goes(app, "inactive", "active");
    expect(result(app)).toBe(`${name} dismissed`);
    await expectLocked(app);
    await unlock(app);
  }
}, 120_000);

/** What the person sees and the host is asked, after each change of the app's state. */
async function trace(app: App): Promise<string[]> {
  const before = locks(app);
  const seen: string[] = [];
  for (const state of ["inactive", "active", "inactive", "background", "inactive", "active"] as const) {
    await app.setLifecycle(state);
    seen.push(`${state}: cover ${covered(app)}, PIN page ${app.shows("id:owner-lock-page")}, locks ${locks(app) - before}`);
  }
  return seen;
}

for (const [system, options] of [
  ["iPhone", { width: 390, height: 844, platform: "ios" }],
  ["iPad", { width: 1024, height: 1366, platform: "ios" }],
  ["Mac", { width: 1280, height: 900, platform: "macos" }],
  ["Windows", { width: 1280, height: 900, platform: "windows" }],
  ["Linux", { width: 1280, height: 900, platform: "linux" }],
] as const)
  test(`${system}: these screens change nothing about the lock, and their answer always arrives`, async () => {
    const app = await typing(options);
    const alone = await trace(app);
    if (app.shows("id:owner-lock-page")) await unlock(app);
    for (const name of names(app)) {
      await ask(app, name);
      expect(await trace(app)).toEqual(alone);
      await answer(app, "picked");
      expect(result(app)).toBe(`${name} picked`);
      if (app.shows("id:owner-lock-page")) await unlock(app);
    }
  }, 120_000);
