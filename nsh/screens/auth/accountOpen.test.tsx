// A3a's account-open page side: a relaunch or sign-in waits behind Opening/Moving until the host's commit,
// a blocked move offers Try again, and the migration pages really sign the account out. The host calls are
// AuthDemo's deterministic fakes; no network.
import { type App, expect, open, test } from "nsh/test";

const ENTRY = "../../AuthDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const, clock: {} };
const BASE = { demo: true, years: true, mode: "solo", firstRun: false, gate: true, readout: true };

async function run(app: App, ms: number): Promise<void> {
  await (app.clock as unknown as { runFor(ms: number): Promise<void> }).runFor(ms);
}

function hostCalls(app: App): string[] {
  const line = app.texts().find((t) => t.startsWith("calls:")) ?? "";
  const list = line.slice("calls:".length).trim();
  return list && list !== "none" ? list.split(",") : [];
}

async function toCode(app: App): Promise<void> {
  await app.waitFor("id:gate-start");
  await app.press("id:gate-start-continue");
  await app.waitFor("id:gate-email-page");
  await app.type("id:gate-email", "juana@example.com");
  await app.press("id:gate-continue");
  await app.waitFor("id:gate-code-page", { timeout: 15000 });
}

for (const kind of ["opening", "moving"] as const) {
  test(`desktop: a relaunch stored sign-in waits on ${kind}; the sign-in page is never shown`, async () => {
    const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, claim: kind, commitAfter: 3 } } });
    await run(app, 100);
    expect(app.shows("id:gate-start")).toBe(false);
    await run(app, 3200);
    expect(app.shows("id:frame")).toBe(true);
    expect(app.shows("id:gate-start")).toBe(false);
  }, 30_000);
}

test("desktop: a sign-in waits on Moving and Home loads the kept values only after commit", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, signInClaim: "moving", commitAfter: 3 } } });
  await toCode(app);
  await app.type("id:gate-code-boxes", "246810");
  await app.waitFor("id:migration-moving", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
  await run(app, 3200);
  expect(app.shows("id:frame")).toBe(true);
  expect(app.texts()).toContain("returns: 000123453 | deadlines: 000123453 | taxpayers: 000123453");
}, 30_000);



test("desktop: the first account sign-in sets the device PIN before Home", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, ownerRoom: true, ownerPinSet: false, tinsfake: true } } });
  await toCode(app);
  await app.type("id:gate-code-boxes", "246810");
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
  const before = hostCalls(app).filter((call) => call === "account_tins(0)").length;
  await app.type("id:set-pin-first", "1234");
  await app.type("id:set-pin-again", "1234");
  await app.press("id:set-pin-done");
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.waitUntil(() => hostCalls(app).filter((call) => call === "account_tins(0)").length > before, { timeout: 5000 });
  await run(app, 500);
  expect(hostCalls(app).filter((call) => call === "account_tins(0)").length).toBe(before + 1);
}, 30_000);

test("desktop: Set PIN offers Windows Hello, and accepting enables it once before the room proceeds", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, ownerRoom: true, ownerPinSet: false, ownerBiometricOffer: true, ownerBiometricKind: "windows_hello" } } });
  await toCode(app);
  await app.type("id:gate-code-boxes", "246810");
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.type("id:set-pin-first", "1234");
  await app.type("id:set-pin-again", "1234");
  await app.press("id:set-pin-done");
  await app.waitFor("id:biometric-offer-page", { timeout: 5000 });
  expect(app.texts()).toContain("Anyone whose face or fingerprint is set up on this device can unlock Buwiz Forms. Windows Hello may accept its own PIN.");
  await app.press("id:biometric-offer-yes");
  await app.waitUntil(() => hostCalls(app).includes("set_owner_biometrics true"), { timeout: 5000 });
  expect(hostCalls(app).filter((call) => call === "set_owner_biometrics true")).toHaveLength(1);
  await app.waitFor("id:frame", { timeout: 5000 });
}, 30_000);

test("desktop: Set PIN's Windows Hello offer can be declined without enabling it, and no offer appears without Hello", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, ownerRoom: true, ownerPinSet: false, ownerBiometricOffer: true, ownerBiometricKind: "windows_hello" } } });
  await toCode(app);
  await app.type("id:gate-code-boxes", "246810");
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.type("id:set-pin-first", "1234");
  await app.type("id:set-pin-again", "1234");
  await app.press("id:set-pin-done");
  await app.waitFor("id:biometric-offer-page", { timeout: 5000 });
  await app.press("id:biometric-offer-not-now");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(hostCalls(app)).not.toContain("set_owner_biometrics true");

  const plain = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, ownerRoom: true, ownerPinSet: false } } });
  await toCode(plain);
  await plain.type("id:gate-code-boxes", "246810");
  await plain.waitFor("id:set-pin-page", { timeout: 5000 });
  await plain.type("id:set-pin-first", "1234");
  await plain.type("id:set-pin-again", "1234");
  await plain.press("id:set-pin-done");
  await plain.waitFor("id:frame", { timeout: 5000 });
  expect(plain.shows("id:biometric-offer-page")).toBe(false);
}, 30_000);

test("desktop: a first sign-in without first-run setup shows setup after Set PIN, never a blank page", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, gate: true, readout: true, ownerRoomAfterSignIn: true, ownerPinSet: false } } });
  await toCode(app);
  await app.type("id:gate-code-boxes", "246810");
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.type("id:set-pin-first", "1234");
  await app.type("id:set-pin-again", "1234");
  await app.press("id:set-pin-done");
  await app.waitFor("id:setup-card", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
  await app.press("id:setup-solo");
  await app.waitFor("id:frame", { timeout: 5000 });
}, 30_000);

test("desktop: Lock app after a first sign-in locks the room it opened, not the account gate", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, ownerRoomAfterSignIn: true, ownerPinSet: false } } });
  await toCode(app);
  await app.type("id:gate-code-boxes", "246810");
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.type("id:set-pin-first", "1234");
  await app.type("id:set-pin-again", "1234");
  await app.press("id:set-pin-done");
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:gate-start")).toBe(false);
}, 30_000);

test("desktop: a locked account with setup unfinished shows the lock first, then setup after its PIN", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, gate: true, readout: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", unlocked: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:setup-card")).toBe(false);
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:setup-card", { timeout: 5000 });
}, 30_000);

test("desktop: a locked account offers an enabled biometric on the lock page", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerBiometric: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.waitFor("id:lock-biometric", { timeout: 5000 });
}, 30_000);

test("desktop: a delayed Windows Hello availability read still shows the button and asks once by itself", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerBiometric: true, ownerBiometricKind: "windows_hello", ownerBiometricStateMs: 200, ownerBiometricUnlockMs: 1000 } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.waitFor("id:lock-biometric", { timeout: 5000 });
  expect(app.shows("id:owner-lock-pin")).toBe(true);
  expect(app.texts()).toContain("Unlock with Windows Hello");
  await app.waitFor("text:calls: unlock_owner_biometric", { timeout: 5000 });
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(app.texts()).toContain("calls: unlock_owner_biometric");
  expect(app.texts()).not.toContain("calls: unlock_owner_biometric,unlock_owner_biometric");
}, 30_000);

test("desktop: a locked account names only the masked account, refuses a wrong PIN and opens on its PIN", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
  expect(app.texts()).toContain("ju•••@example.com");
  expect(app.texts()).not.toContain("juana@example.com");
  await app.type("id:owner-lock-pin", "0000");
  await app.waitFor("id:owner-lock-error", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
}, 30_000);

test("desktop: Lock app locks the account room; Forgot PIN says to try again later", async () => {
  const app = await open(ENTRY, { ...WIDE, platform: "linux" as const, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234", ownerProof: "unavailable" } } });
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
  await app.press("id:lock-forgot");
  await app.waitFor("text:PIN reset is not available yet. Try again later.", { timeout: 5000 });
  await app.wait(300);
  expect(app.shows("id:owner-lock-page")).toBe(true);
  expect(app.shows("id:set-pin-page")).toBe(false);
}, 30_000);

test("phone: Client sign-in from the owner lock shows the sign-in page, never the owner's frame", async () => {
  const app = await open(ENTRY, { host: { params: { ...BASE, second: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
  expect(app.shows("id:owner-lock-page")).toBe(false);
  expect(app.shows("id:auth-open")).toBe(false);
  expect(app.shows("id:auth-owner-pin-return")).toBe(true);
}, 30_000);

test("phone: Back to owner PIN leaves client sign-in, can be chosen again, and unlocks as the owner", async () => {
  const app = await open(ENTRY, { host: { params: { ...BASE, second: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.press("id:auth-owner-pin-return");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:sign-in")).toBe(false);
  expect(app.shows("id:frame")).toBe(false);
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  expect(app.shows("id:auth-owner-pin-return")).toBe(true);
  await app.press("id:auth-owner-pin-return");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.texts()).toContain("session: open");
}, 30_000);



test("phone: backgrounding a client session returns to the owner lock", async () => {
  const app = await open(ENTRY, { width: 390, height: 844, platform: "android", host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.setLifecycle("background");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);



test("phone: the owner PIN ends a locked client scope, then returns as the owner", async () => {
  const app = await open(ENTRY, { width: 390, height: 844, platform: "android", host: { params: { ...BASE, second: true, pins: { "000111225": "4321", "000123453": "1234" }, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.setLifecycle("background");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  // #1058: a correct owner PIN after a client session opens the frame in one step.
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.texts()).toContain("session: open");
}, 30_000);

test("phone: a relaunch with a persisted client record opens locked, never Set PIN, and the owner returns", async () => {
  const params = { ...BASE, second: true, pins: { "000111225": "4321" }, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true };
  const app = await open(ENTRY, { width: 390, height: 844, platform: "android", host: { params } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.waitUntil(() => app.storage()["fixture.owner-client-record"] === "1");

  // Process death starts a new engine over the device's kept storage. The host-side client record still
  // redacts the owner's credential facts; null is locked, never a Set PIN page.
  const relaunch = await open(ENTRY, { width: 390, height: 844, platform: "android", storage: app.storage(), host: { params } });
  await relaunch.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(relaunch.shows("id:set-pin-page")).toBe(false);
  expect(relaunch.shows("id:frame")).toBe(false);
  await relaunch.type("id:owner-lock-pin", "1234");
  await relaunch.waitFor("id:frame", { timeout: 5000 });
  expect(relaunch.texts()).toContain("session: open");
}, 30_000);

test("desktop: Forgot PIN's owner proof resets the PIN and the room opens straight from Set PIN", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerResetProof: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-forgot");
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.type("id:set-pin-first", "2468");
  await app.type("id:set-pin-again", "2468");
  await app.press("id:set-pin-done");
  await app.waitFor("id:frame", { timeout: 5000 });
}, 30_000);

for (const os of ["macos", "windows", "ios"] as const) {
  test(`desktop: Forgot PIN after a lock since sign-in continues to the email reset on ${os}`, async () => {
    const app = await open(ENTRY, { ...WIDE, platform: os, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234", ownerResetCode: true } } });
    await app.waitFor("id:frame", { timeout: 5000 });
    await app.keyboard.press("mod+l");
    await app.waitFor("id:owner-lock-page", { timeout: 5000 });
    await app.press("id:lock-forgot");
    await app.waitFor("id:lock-reset-panel", { timeout: 5000 });
    expect(app.shows("id:set-pin-page")).toBe(false);
    expect(app.texts()).not.toContain("PIN reset is not available yet. Try again later.");
    await app.type("id:lock-reset-code", "246810");
    await app.waitFor("id:set-pin-page", { timeout: 5000 });
  }, 30_000);
}

test("desktop: a refused reset PIN returns to the owner PIN page", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerResetProof: true, ownerProofExpiresBeforeSet: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-forgot");
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.type("id:set-pin-first", "2468");
  await app.type("id:set-pin-again", "2468");
  await app.press("id:set-pin-done");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:set-pin-page")).toBe(false);
  expect(app.shows("id:lock-forgot")).toBe(true);
}, 30_000);

test("desktop: an expired first-owner-PIN proof returns to the proof page", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: false, ownerLocked: true, firstPinProofRequired: true, firstPinRecoveryKey: "AAAA-BBBB-CCCC-DDDD", ownerResetProof: true, ownerProofExpiresBeforeSet: true } } });
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.type("id:set-pin-first", "2468");
  await app.type("id:set-pin-again", "2468");
  await app.press("id:set-pin-done");
  await app.waitFor("id:first-pin-proof-page", { timeout: 5000 });
  expect(app.shows("id:set-pin-page")).toBe(false);
  expect(app.shows("id:first-pin-proof-key")).toBe(true);
}, 30_000);

test("desktop: Not you? Sign out asks first with the waiting count, then returns to the account gate", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, signOut: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerWaiting: 2 } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-sign-out");
  await app.waitFor("id:lock-sign-out-ask", { timeout: 5000 });
  expect(app.texts()).toContain("2 returns are still waiting to be sent.");
  await app.press("id:lock-sign-out-confirm");
  await app.waitFor("id:gate-start", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);


test("phone: a plain inactive edge covers the app", async () => {
  const app = await open(ENTRY, { host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234" } } });
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.setLifecycle("inactive");
  expect(app.shows("id:app-switcher-cover")).toBe(true);
}, 30_000);

test("phone: the app's own system prompt pending does not cover it, and the answer ends the exception", async () => {
  const app = await open(ENTRY, { host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerBiometric: true, ownerBiometricUnlockMs: 1500 } } });
  await app.waitFor("id:lock-biometric", { timeout: 5000 });
  await app.press("id:lock-biometric");
  await app.setLifecycle("inactive");
  expect(app.shows("id:app-switcher-cover")).toBe(false);
  expect(app.shows("id:owner-lock-page")).toBe(true);
  await app.waitFor("id:app-switcher-cover", { timeout: 5000 });
}, 30_000);

test("phone: going to the background locks and the switcher cover is the logo alone", async () => {
  const app = await open(ENTRY, { host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234" } } });
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.setLifecycle("background");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.waitFor("id:app-switcher-cover", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);

test("desktop: wake locks; minimising alone is not a lock event in the decision table", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234" } } });
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.wake();
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);

test("desktop: owner PIN accepted with an open offer pending shows the offer, not Home; Not now then opens Home", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerUnlockMigration: "offered" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:migration-offer")).toBe(false);
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:migration-offer", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
  await app.press("id:migration-offer-not-now");
  await app.waitFor("id:frame", { timeout: 5000 });
}, 30_000);

test("desktop: a deferred first claim answered first-run before the owner proof returns", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, gate: true, readout: true, firstRun: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "2468", deferredClaim: "solo" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:setup-card")).toBe(false);
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.shows("id:setup-card")).toBe(false);
  expect(app.texts()).toContain("returns: none | deadlines: none | taxpayers: 000123453");
}, 30_000);

test("desktop: a failed deferred first claim leaves first-run setup in place", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, gate: true, readout: true, firstRun: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "2468", deferredClaim: "fail" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:setup-card", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);

test("desktop: a first-claim legacy page waits behind a set owner PIN, then returns after the owner unlock", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerUnlockMigration: "legacy_unlock" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:legacy-unlock")).toBe(false);
  expect(app.shows("id:frame")).toBe(false);
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:legacy-unlock", { timeout: 5000 });
  expect(app.shows("id:owner-lock-page")).toBe(false);
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);

test("desktop: with no owner PIN yet, the first-claim legacy page comes first as today", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: false, ownerLocked: true, ownerUnlockMigration: "legacy_unlock" } } });
  await app.waitFor("id:legacy-unlock", { timeout: 5000 });
  expect(app.shows("id:owner-lock-page")).toBe(false);
  expect(app.shows("id:set-pin-page")).toBe(false);
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);

test("desktop: adding an unlocked offer re-reads the tax profile list before Home", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerUnlockMigration: "offered", offerAddsProfile: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:migration-offer", { timeout: 5000 });
  expect(app.texts()).toContain("returns: 000123453 | deadlines: 000123453 | taxpayers: 000123453");
  await app.press("id:migration-offer-add");
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.waitFor("id:home-tp-123456788", { timeout: 5000 });
  expect(app.texts()).toContain("returns: 000123453 | deadlines: 000123453 | taxpayers: 000123453,123456788");
  await app.press("id:context-pill");
  await app.waitFor("id:panel-tp-123456788", { timeout: 5000 });
}, 30_000);

test("phone: a lock event hides the legacy page, and the owner proof brings it back empty", async () => {
  const app = await open(ENTRY, { width: 390, height: 844, platform: "ios", host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerUnlockMigration: "legacy_unlock" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:legacy-unlock", { timeout: 5000 });
  await app.type("id:legacy-unlock-pin", "1");
  expect(app.value("id:legacy-unlock-pin")).toBe("1");
  await app.setLifecycle("background");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:legacy-unlock")).toBe(false);
  expect(app.texts()).not.toContain("This older data is locked.");
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:legacy-unlock", { timeout: 5000 });
  expect(app.value("id:legacy-unlock-pin")).toBe("");
}, 30_000);

test("phone: a lock event hides the offer page, and the owner proof brings it back", async () => {
  const app = await open(ENTRY, { width: 390, height: 844, platform: "ios", host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerUnlockMigration: "offered" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:migration-offer", { timeout: 5000 });
  await app.setLifecycle("background");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:migration-offer")).toBe(false);
  expect(app.texts()).not.toContain("Tax profiles from an older version of Buwiz Forms were found on this device.");
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:migration-offer", { timeout: 5000 });
}, 30_000);

test("desktop: a lock over the recovery-key step hides the key until the owner unlock", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, gate: true, readout: true, firstRun: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "2468" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:setup-card", { timeout: 5000 });
  await app.press("id:setup-helpdesk");
  await app.type("id:setup-admin-pin", "1357");
  await app.press("id:setup-pin-submit");
  await app.waitFor("id:setup-key-card", { timeout: 5000 });
  const key = app.texts().find((text) => /^[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}-[A-Z0-9]{4}$/.test(text));
  expect(key).toBeTruthy();
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:setup-key-card")).toBe(false);
  expect(app.shows("id:setup-key-done")).toBe(false);
  if (key) expect(app.texts()).not.toContain(key);
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:setup-key-card", { timeout: 5000 });
  if (key) expect(app.texts()).toContain(key);
}, 30_000);

test("desktop: soloPending with the gate locked puts no solo-taxpayer node in the tree until the owner unlock", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { gate: true, readout: true, firstRun: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "2468" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:setup-card", { timeout: 5000 });
  await app.press("id:setup-solo");
  await app.waitFor("id:setup-taxpayer", { timeout: 5000 });
  await app.type("id:new-tp-name", "Typed Before Lock");
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:setup-taxpayer")).toBe(false);
  expect(app.shows("id:new-tp-name")).toBe(false);
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:setup-taxpayer", { timeout: 5000 });
}, 30_000);

test("desktop: a lock over the access-error card hides it until the owner unlock", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, gate: true, readout: true, firstRun: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "2468", authFails: "injected access failure" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:access-error-card", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:access-error-card")).toBe(false);
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:access-error-card", { timeout: 5000 });
}, 30_000);

test("desktop: the Lock key on the offer page locks the owner room", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerUnlockMigration: "offered" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 15000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:migration-offer", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:migration-offer")).toBe(false);
  expect(app.texts()).not.toContain("Tax profiles from an older version of Buwiz Forms were found on this device.");
  expect(hostCalls(app)).toContain("lock_now");
}, 30_000);

test("desktop: the Lock key on the old-file page locks the owner room", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerUnlockMigration: "legacy_unlock" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 15000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:legacy-unlock", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:legacy-unlock")).toBe(false);
  expect(app.texts()).not.toContain("This older data is locked.");
  expect(hostCalls(app)).toContain("lock_now");
}, 30_000);

test("desktop: the Lock key on the signed-out page still does nothing", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, gate: true } } });
  await app.waitFor("id:gate-start", { timeout: 15000 });
  await app.keyboard.press("mod+l");
  await app.wait(300);
  expect(app.shows("id:gate-start")).toBe(true);
  expect(app.shows("id:owner-lock-page")).toBe(false);
  expect(hostCalls(app)).not.toContain("lock_now");
}, 30_000);

test("phone: with no owner PIN yet, a lock event leaves the legacy page up", async () => {
  const app = await open(ENTRY, { width: 390, height: 844, platform: "ios", host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: false, ownerLocked: true, ownerUnlockMigration: "legacy_unlock" } } });
  await app.waitFor("id:legacy-unlock", { timeout: 5000 });
  await app.setLifecycle("background");
  expect(app.shows("id:owner-lock-page")).toBe(false);
  expect(app.shows("id:legacy-unlock")).toBe(true);
}, 30_000);

test("desktop: owner PIN accepted with a locked offer pending shows the legacy unlock page, not Home", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerUnlockMigration: "legacy_unlock" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:legacy-unlock", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);

test("desktop: owner PIN accepted with nothing pending shows Home as today", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234" } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.shows("id:migration-offer")).toBe(false);
  expect(app.shows("id:legacy-unlock")).toBe(false);
}, 30_000);

test("desktop: a biometric owner unlock takes the same migration path as the owner PIN", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", ownerBiometric: true, ownerUnlockMigration: "offered" } } });
  await app.waitFor("id:lock-biometric", { timeout: 5000 });
  await app.press("id:lock-biometric");
  await app.waitFor("id:migration-offer", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);

test("desktop: a blocked move shows its page and Try again starts the polling again", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, migrationBlocked: "transient", commitAfter: 3 } } });
  await run(app, 100);
  expect(app.shows("id:migration-transient")).toBe(true);
  expect(app.shows("id:gate-start")).toBe(false);
  const before = app.texts().find((t) => t.startsWith("migration reads:")) ?? "migration reads: 0";
  await app.press("id:migration-try-again");
  await run(app, 100);
  const after = app.texts().find((t) => t.startsWith("migration reads:")) ?? "migration reads: 0";
  expect(after).not.toBe(before);
  await run(app, 3200);
  expect(app.shows("id:frame")).toBe(true);
}, 30_000);

test("desktop: permanent is a Home note, never a blocking migration page", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, migrationBlocked: "permanent", unlocked: true } } });
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.shows("id:migration-permanent")).toBe(false);
  expect(app.shows("id:migration-moving")).toBe(false);
  await app.waitFor("id:home-migration-note", { timeout: 5000 });
  expect(app.texts().some((t) => t.includes("Tax profiles from an earlier version of Buwiz Forms could not be moved"))).toBe(true);
}, 30_000);

test("desktop: opening and moving do not flash between their two sentences when the host flips once", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, claim: "opening", flip: "moving", commitAfter: 6 } } });
  await run(app, 1200);
  expect(app.texts()).toContain("Opening your account…");
  await run(app, 1200);
  expect(app.texts()).toContain("Opening your account…");
  expect(app.texts()).not.toContain("Moving your returns…");
}, 30_000);

for (const [kind, page, control] of [
  ["transient", "migration-transient", "migration-transient-sign-out"],
  ["offered", "migration-offer", "migration-offer-not-now"],
] as const) {
  test(`desktop: moving becomes ${kind} only after commit${kind === "offered" ? "; dismissing it shows the committed room" : ""}`, async () => {
    const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, claim: "moving", flip: kind, commitAfter: 3, gateProbe: true } } });
    await app.waitFor("id:migration-moving", { timeout: 5000 });
    await run(app, 3200);
    await app.waitFor(`id:${page}`, { timeout: 5000 });
    expect(app.shows("id:migration-moving")).toBe(false);
    expect(app.shows(`id:${control}`)).toBe(true);
    expect(app.texts()).toContain(kind === "transient" ? "gate: locked" : "gate: unlocked");
    if (kind === "offered") {
      await app.press("id:migration-offer-not-now");
      await app.waitFor("id:frame", { timeout: 5000 });
      expect(app.shows("id:migration-offer")).toBe(false);
      expect(app.texts()).toContain("returns: 000123453 | deadlines: 000123453 | taxpayers: 000123453");
    }
  }, 30_000);
}

for (const [kind, page, button] of [
  ["transient", "migration-transient", "migration-transient-sign-out"],
  ["moved_not_opened", "migration-moved-not-opened", "migration-moved-sign-out"],
] as const) {
  test(`desktop: ${kind} Sign out really signs out before the gate locks`, async () => {
    const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, migrationBlocked: kind, signOut: true } } });
    await run(app, 100);
    expect(app.shows(`id:${page}`)).toBe(true);
    await app.press(`id:${button}`);
    await app.waitFor("id:gate-start", { timeout: 5000 });
    expect(app.shows("id:frame")).toBe(false);
    const calls = app.texts().find((t) => t.startsWith("calls:")) ?? "";
    const signOutAt = calls.indexOf("cloud_account_sign_out");
    const closeAt = calls.indexOf("cloud_account_session_closed");
    expect(signOutAt >= 0).toBe(true);
    expect(closeAt > signOutAt).toBe(true);
    // The relaunch shape the successful sign-out leaves: no stored sign-in, no migration page, the gate's first page.
    const relaunch = await open(ENTRY, { ...WIDE, host: { params: { ...BASE } } });
    await run(relaunch, 100);
    expect(relaunch.shows("id:gate-start")).toBe(true);
    expect(relaunch.shows("id:frame")).toBe(false);
  }, 30_000);
}

test("desktop: a refused migration Sign out shows the host sentence and keeps the sign-in", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, migrationBlocked: "transient", signOutError: "The account could not be signed out." } } });
  await run(app, 100);
  expect(app.shows("id:migration-transient")).toBe(true);
  await app.press("id:migration-transient-sign-out");
  await app.waitFor("text:The account could not be signed out.", { timeout: 5000 });
  expect(app.shows("id:migration-transient")).toBe(true);
  expect(app.shows("id:gate-start")).toBe(false);
  const calls = app.texts().find((t) => t.startsWith("calls:")) ?? "";
  expect(calls).toContain("cloud_account_sign_out");
  expect(calls).not.toContain("cloud_account_session_closed");
}, 30_000);

// #798 A: a throw inside loadKept before the admin-lock read must leave the frame locked: the finally
// used to clear the lock anyway, skipping the admin PIN or authenticator screen for the session.
test("desktop: a throw inside loadKept leaves the frame locked and the gate up", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, claim: "moving", commitAfter: 3, keptThrow: true } } });
  await run(app, 100);
  expect(app.shows("id:frame")).toBe(false);
  await run(app, 4200);
  // The commit came, loadKept threw: the frame never opens and the gate is still up.
  expect(app.shows("id:frame")).toBe(false);
  expect(app.shows("id:home-migration-note")).toBe(false);
}, 30_000);

// #798 E: a start route after a delayed sign-in runs only once the frame is unlocked: before the fix
// the route ran first, and openPalette refused while the frame was hidden.
test("desktop: a start route after a delayed sign-in opens the palette", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, signInClaim: "moving", commitAfter: 3, start: "palette=calendar" } } });
  await toCode(app);
  await app.type("id:gate-code-boxes", "246810");
  await app.waitFor("id:migration-moving", { timeout: 5000 });
  await run(app, 3200);
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.waitFor("id:palette-input", { timeout: 5000 });
  expect(app.value("id:palette-input")).toBe("calendar");
}, 30_000);

// #798 B: the commit lands between the locked gate read and the migration read. The migration read
// answers permanent or offered; the gate must be re-read before polling stops, or it stays over the open account.
test("desktop: a commit between the reads with a permanent note still opens the frame", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, migrationBlocked: "permanent", lateCommit: true } } });
  await run(app, 200);
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.shows("id:gate-start")).toBe(false);
}, 30_000);

test("desktop: a commit between the reads with the offer: Not now shows the room, not the gate", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, migrationBlocked: "offered", lateCommit: true } } });
  await run(app, 200);
  await app.waitFor("id:migration-offer", { timeout: 5000 });
  await app.press("id:migration-offer-not-now");
  await run(app, 300);
  expect(app.shows("id:frame")).toBe(true);
  expect(app.shows("id:gate-start")).toBe(false);
}, 30_000);

test("phone: a missed Android background still locks a client session on return", async () => {
  const app = await open(ENTRY, { width: 390, height: 844, platform: "android", host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame", { timeout: 5000 });
  // Android can suspend before its stopped/background value reaches the shell. The paused/inactive
  // value is seen first; when the shell next sees active, the client frame must not return.
  await app.setLifecycle("inactive");
  await app.setLifecycle("active");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);

test("phone: a lock-read failure inside the client-ending PIN check is a plain retry or the client-ended message, never Wrong PIN (#1056)", async () => {
  const params = { ...BASE, second: true, pins: { "000111225": "4321" }, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true, ownerLockReadFailAfterLockNow: 3 };
  const app = await open(ENTRY, { width: 390, height: 844, platform: "android", host: { params } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.setLifecycle("background");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  // #1058's one-step flow: a correct owner PIN opens the frame directly, so the read-failure surface
  // is what a wrong PIN meets — the injected failure inside the check is a plain retry, never Wrong PIN.
  await app.type("id:owner-lock-pin", "9999");
  await app.wait(1500);
  expect(app.shows("id:owner-lock-error")).toBe(false);
  expect(app.texts()).not.toContain("Wrong PIN.");
  expect(app.shows("id:owner-lock-read-retry")).toBe(true);
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
}, 30_000);

test("desktop: a direct setup finish is dead while the owner gate is locked, and the same key finishes after the unlock", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, gate: true, readout: true, firstRun: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "2468", setupActionProbe: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:setup-card", { timeout: 5000 });
  await app.press("id:setup-helpdesk");
  await app.type("id:setup-admin-pin", "1357");
  await app.press("id:setup-pin-submit");
  await app.waitFor("id:setup-key-card", { timeout: 5000 });
  const key = app.texts().find((text) => /^[A-Z0-9]{4}(-[A-Z0-9]{4}){3}$/.test(text));
  expect(key).toBeTruthy();
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:demo-finish-helpdesk");
  await app.wait(100);

  expect(app.texts()).toContain("setup state: step=helpdesk-key pending=helpdesk key=held");
  expect(app.texts()).toContain("session: open");
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:setup-key-card", { timeout: 5000 });
  if (key) expect(app.texts()).toContain(key);
  await app.press("id:setup-key-done");
  await app.waitFor("text:session: admin", { timeout: 5000 });
}, 30_000);

test("desktop: the owner PIN page's focus order has only its own controls while setup is locked away", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, gate: true, readout: true, firstRun: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "2468", clientHandoff: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:setup-card", { timeout: 5000 });
  await app.press("id:setup-helpdesk");
  await app.type("id:setup-admin-pin", "1357");
  await app.press("id:setup-pin-submit");
  await app.waitFor("id:setup-key-card", { timeout: 5000 });
  const key = app.texts().find((text) => /^[A-Z0-9]{4}(-[A-Z0-9]{4}){3}$/.test(text));
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });

  await app.keyboard.press("tab");
  await app.keyboard.press("7");
  expect(app.value("id:owner-lock-pin")).toBe("7");
  await app.keyboard.press("Backspace");
  expect(app.value("id:owner-lock-pin")).toBe("");
  await app.keyboard.press("tab");
  await app.keyboard.press("7");
  expect(app.value("id:owner-lock-pin")).toBe("");
  await app.keyboard.press("tab");
  await app.keyboard.press("7");
  expect(app.value("id:owner-lock-pin")).toBe("");
  await app.keyboard.press("tab");
  await app.keyboard.press("7");
  expect(app.value("id:owner-lock-pin")).toBe("7");

  expect(app.texts()).toContain("setup state: step=helpdesk-key pending=helpdesk key=held");
  expect(app.shows("id:owner-lock-page")).toBe(true);
}, 30_000);

test("desktop: a lock with only client PINs returns to Set PIN; a normal owner room stays locked", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, unlocked: true, ownerRoom: true, ownerPinSet: false, ownerLocked: false, clientCredentialOnly: true, clientHandoff: true } } });
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.wait(150);
  expect(app.shows("id:set-pin-page")).toBe(true);
  expect(app.shows("id:owner-lock-page")).toBe(false);

  const normal = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234" } } });
  await normal.waitFor("id:frame", { timeout: 5000 });
  await normal.keyboard.press("mod+l");
  await normal.waitFor("id:owner-lock-page", { timeout: 5000 });
}, 30_000);

test("desktop: a lock before the first owner PIN after a locked older file asks for proof and offers no client entry", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, unlocked: true, ownerRoom: true, ownerPinSet: false, ownerLocked: false, clientCredentialOnly: true, clientHandoff: true, firstPinProofRequired: true, firstPinRecoveryKey: "AAAA-BBBB-CCCC-DDDD" } } });
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:first-pin-proof-page", { timeout: 5000 });
  expect(app.shows("id:set-pin-page")).toBe(false);
  expect(app.shows("id:lock-client-sign-in")).toBe(false);
  expect(app.texts()).not.toContain("Client sign-in");
  expect(app.shows("id:first-pin-proof-key")).toBe(true);
}, 30_000);

test("desktop: client sign-in cannot replace the locked recovery-key step or finish it", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, gate: true, readout: true, firstRun: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "2468", clientHandoff: true, setupActionProbe: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:setup-card", { timeout: 5000 });
  await app.press("id:setup-helpdesk");
  await app.type("id:setup-admin-pin", "1357");
  await app.press("id:setup-pin-submit");
  await app.waitFor("id:setup-key-card", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });

  expect(app.shows("id:lock-client-sign-in")).toBe(false);
  await app.press("id:demo-client-sign-in");
  await app.wait(100);
  expect(app.shows("id:owner-lock-page")).toBe(true);
  expect(app.shows("id:sign-in")).toBe(false);
  expect(app.shows("id:setup-key-card")).toBe(false);
  await app.press("id:demo-finish-helpdesk");
  await app.wait(100);
  expect(app.texts()).toContain("setup state: step=helpdesk-key pending=helpdesk key=held");
  expect(app.texts()).toContain("session: open");
  expect(app.shows("id:frame")).toBe(false);
}, 30_000);

test("desktop: client sign-in cannot replace a locked older-data page", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true, ownerUnlockMigration: "offered", setupActionProbe: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:migration-offer", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });

  expect(app.shows("id:migration-offer")).toBe(false);
  expect(app.shows("id:lock-client-sign-in")).toBe(false);
  await app.press("id:demo-client-sign-in");
  await app.wait(100);
  expect(app.shows("id:owner-lock-page")).toBe(true);
  expect(app.shows("id:sign-in")).toBe(false);
  expect(app.shows("id:migration-offer")).toBe(false);
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:migration-offer", { timeout: 5000 });
}, 30_000);

test("desktop: the owner's way back from client entry restores the same admin session", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, years: true, mode: "helpdesk", adminPin: "1234", firstRun: false, gate: true, readout: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "2468", clientHandoff: true } } });
  await app.waitFor("id:auth-card", { timeout: 5000 });
  await app.type("id:auth-tin", "000000000");
  await app.type("id:auth-tp-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.texts()).toContain("session: admin");

  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.press("id:auth-owner-pin-return");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "2468");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.texts()).toContain("session: admin");
  expect(app.shows("id:sign-in")).toBe(false);
}, 30_000);

test("desktop: an owner proof after client entry from a locked client session opens the owner's frame", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, mode: "helpdesk", adminPin: "1357", unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234", clientHandoff: true } } });
  await app.waitFor("id:auth-card", { timeout: 5000 });
  await app.type("id:auth-tin", "000000000");
  await app.type("id:auth-tp-pin", "1357");
  await app.waitFor("id:frame", { timeout: 5000 });

  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("text:session: taxpayer 000111225", { timeout: 5000 });

  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.press("id:auth-owner-pin-return");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.texts()).toContain("session: open");
  expect(app.texts()).toContain("returns: 000111225,000123453 | deadlines: 000111225,000123453 | taxpayers: 000111225,000123453");
}, 30_000);

for (const os of ["macos", "windows", "ios"] as const) {
  test(`desktop: a Forgot PIN reset after a client session opens the owner's frame on ${os}`, async () => {
    const app = await open(ENTRY, { ...WIDE, platform: os, host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, mode: "helpdesk", adminPin: "1357", unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234", clientHandoff: true, ownerResetCode: true } } });
    await app.waitFor("id:auth-card", { timeout: 5000 });
    await app.type("id:auth-tin", "000000000");
    await app.type("id:auth-tp-pin", "1357");
    await app.waitFor("id:frame", { timeout: 5000 });

    await app.keyboard.press("mod+l");
    await app.waitFor("id:owner-lock-page", { timeout: 5000 });
    await app.press("id:lock-client-sign-in");
    await app.waitFor("id:sign-in", { timeout: 5000 });
    await app.type("id:auth-tin", "000111225");
    await app.type("id:auth-tp-pin", "4321");
    await app.waitFor("text:session: taxpayer 000111225", { timeout: 5000 });

    await app.keyboard.press("mod+l");
    await app.waitFor("id:owner-lock-page", { timeout: 5000 });
    await app.press("id:lock-forgot");
    await app.waitFor("id:lock-reset-panel", { timeout: 5000 });
    await app.type("id:lock-reset-code", "246810");
    await app.waitFor("id:set-pin-page", { timeout: 5000 });
    await app.type("id:set-pin-first", "2468");
    await app.type("id:set-pin-again", "2468");
    await app.press("id:set-pin-done");
    await app.waitFor("id:frame", { timeout: 5000 });
    expect(app.texts()).toContain("session: open");
    expect(app.texts()).not.toContain("session: taxpayer 000111225");
    expect(app.texts()).toContain("returns: 000111225,000123453 | deadlines: 000111225,000123453 | taxpayers: 000111225,000123453");
  }, 30_000);
}

for (const os of ["linux", "android"] as const) {
  test(`desktop: Forgot PIN with a locked client session reaches the email code on ${os}`, async () => {
    const app = await open(ENTRY, { ...WIDE, platform: os, host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, mode: "helpdesk", adminPin: "1357", unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234", clientHandoff: true, ownerResetCode: true } } });
    await app.waitFor("id:auth-card", { timeout: 5000 });
    await app.type("id:auth-tin", "000000000");
    await app.type("id:auth-tp-pin", "1357");
    await app.waitFor("id:frame", { timeout: 5000 });
    await app.keyboard.press("mod+l");
    await app.waitFor("id:owner-lock-page", { timeout: 5000 });
    await app.press("id:lock-client-sign-in");
    await app.waitFor("id:sign-in", { timeout: 5000 });
    await app.type("id:auth-tin", "000111225");
    await app.type("id:auth-tp-pin", "4321");
    await app.waitFor("text:session: taxpayer 000111225", { timeout: 5000 });
    await app.keyboard.press("mod+l");
    await app.waitFor("id:owner-lock-page", { timeout: 5000 });
    await app.press("id:lock-forgot");
    await app.waitFor("id:lock-reset-code", { timeout: 5000 });
    await app.type("id:lock-reset-code", "246810");
    await app.waitFor("id:set-pin-page", { timeout: 5000 });
    await app.type("id:set-pin-first", "2468");
    await app.type("id:set-pin-again", "2468");
    await app.press("id:set-pin-done");
    await app.waitFor("id:frame", { timeout: 5000 });
    expect(app.texts()).toContain("session: open");
    expect(app.texts()).not.toContain("session: taxpayer 000111225");
    expect(app.texts()).toContain("returns: 000111225,000123453 | deadlines: 000111225,000123453 | taxpayers: 000111225,000123453");
  }, 30_000);
}

test("desktop: client sign-in waits while a reset proof is owed its PIN", async () => {
  const app = await open(ENTRY, { ...WIDE, platform: "linux", host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, mode: "helpdesk", adminPin: "1357", unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true, ownerPinResetWaiting: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("text:The owner is setting a new PIN. Try again after that.", { timeout: 5000 });
  expect(app.texts()).not.toContain("session: taxpayer 000111225");
}, 15_000);

test("desktop: a lock from Set PIN after a verified reset leads back to the email code", async () => {
  const app = await open(ENTRY, { ...WIDE, platform: "linux", host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, mode: "helpdesk", adminPin: "1357", unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: true, ownerPin: "1234", clientHandoff: true, ownerResetCode: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-forgot");
  await app.waitFor("id:lock-reset-code", { timeout: 5000 });
  await app.type("id:lock-reset-code", "246810");
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-forgot");
  await app.waitFor("id:lock-reset-code", { timeout: 5000 });
}, 15_000);

test("desktop: a refused admin sign-in during client entry does not make the owner proof restore the client", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, mode: "helpdesk", adminPin: "1357", unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234", clientHandoff: true } } });
  await app.waitFor("id:auth-card", { timeout: 5000 });
  await app.type("id:auth-tin", "000000000");
  await app.type("id:auth-tp-pin", "1357");
  await app.waitFor("id:frame", { timeout: 5000 });

  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.clear("id:auth-tin");
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("text:session: taxpayer 000111225", { timeout: 5000 });

  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.clear("id:auth-tin");
  await app.type("id:auth-tin", "000000000");
  await app.type("id:auth-tp-pin", "1357");
  await app.wait(300);
  expect(app.shows("id:frame")).toBe(false);
  await app.press("id:auth-owner-pin-return");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.texts()).toContain("session: open");
  expect(app.texts()).toContain("returns: 000111225,000123453 | deadlines: 000111225,000123453 | taxpayers: 000111225,000123453");
}, 30_000);

test("phone: after biometric clientEnded the next owner proof returns Home, not legacy sign-in", async () => {
  const app = await open(ENTRY, { width: 390, height: 844, platform: "android", clock: {}, host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234", clientHandoff: true, ownerBiometric: true } } });
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.texts()).toContain("session: taxpayer 000111225");

  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-biometric");
  await app.wait(300);
  expect(app.shows("id:owner-lock-page")).toBe(true);
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.shows("id:sign-in")).toBe(false);
}, 30_000);

test("desktop: locking the client sign-in page leaves only the owner PIN page", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, second: true, unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "1234", clientHandoff: true } } });
  await app.waitFor("id:frame", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.keyboard.press("mod+l");
  await app.wait(150);
  expect(app.shows("id:owner-lock-page")).toBe(true);
  expect(app.shows("id:sign-in")).toBe(false);
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
}, 30_000);

test("desktop: the client sign-in page offers no owner proof path", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, second: true, pins: { "000111225": "4321" }, mode: "helpdesk", adminPin: "1234", unlocked: true, ownerRoom: true, ownerPinSet: true, ownerLocked: false, ownerPin: "2468", clientHandoff: true, ownerProofProbe: true } } });
  await app.waitFor("id:auth-card", { timeout: 5000 });
  await app.type("id:auth-tin", "000000000");
  await app.type("id:auth-tp-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });

  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  const callsBeforeClientEntry = hostCalls(app).length;
  const clientEntryCalls = () => hostCalls(app).slice(callsBeforeClientEntry);
  await app.type("id:auth-tin", "000000000");
  await app.press("id:auth-forgot");
  await app.wait(100);
  expect(app.shows("id:auth-recovery")).toBe(false);
  expect(app.shows("id:auth-recovery-submit")).toBe(false);
  expect(app.shows("id:auth-mac-login")).toBe(false);

  await app.press("id:demo-submit-recovery");
  await app.wait(100);
  await app.press("id:demo-submit-mac-login");
  await app.wait(300);
  expect(clientEntryCalls()).not.toContain("use_recovery_key");
  expect(clientEntryCalls()).not.toContain("mac_login");

  await app.press("id:auth-forgot");
  await app.type("id:auth-tp-pin", "1234");
  await app.wait(100);
  expect(clientEntryCalls()).not.toContain("verify_admin_pin");
  await app.press("id:auth-method");
  await app.type("id:auth-tp-totp", "000000");
  await app.wait(100);
  expect(clientEntryCalls()).not.toContain("verify_admin_totp");
  expect(app.texts()).toContain("This page is only for client sign-in. Use Back to owner PIN.");
  expect(app.shows("id:sign-in")).toBe(true);
  expect(app.shows("id:frame")).toBe(false);

  await app.press("id:auth-method");
  // The boxes keep the caret at their end, so they are emptied digit by digit, as a person does.
  await app.press("id:auth-tin");
  for (let digit = 0; digit < 9; digit++) await app.keyboard.press("backspace");
  expect(app.value("id:auth-tin") ?? "").toBe("");
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame", { timeout: 5000 });
  expect(app.texts()).toContain("session: taxpayer 000111225");
}, 30_000);

test("desktop: an authenticator owner proof also leaves the client sign-in page", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...BASE, second: true, unlocked: true, ownerRoom: true, ownerPinSet: false, ownerLocked: false, ownerTotp: "246810", clientHandoff: true } } });
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.press("id:auth-owner-pin-return");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.type("id:owner-lock-pin", "246810");
  await app.waitFor("id:set-pin-page", { timeout: 5000 });
  expect(app.shows("id:sign-in")).toBe(false);
}, 30_000);
