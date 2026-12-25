// The owner lock and Set PIN components against a recording stub of their injected interface.
import { expect, open, test } from "nsh/test";
import { maskAccount } from "./lockInterface";

const WIDE = { width: 1440, height: 900, platform: "macos" as const };

test("phone: empty lock shows the account, PIN, links and no biometric slot", async () => {
  const app = await open("./LockPagesDemo.tsx", { host: { params: { page: "lock", biometric: "none" } } });
  expect(app.texts()).toContain("an•••@example.com");
  expect(app.shows("id:owner-lock-pin")).toBe(true);
  expect(app.shows("id:lock-biometric")).toBe(false);
  expect(app.texts()).toContain("Forgot PIN?");
  expect(app.texts()).toContain("Not you? Sign out");
  expect(app.texts()).toContain("Client sign-in");
});

test("phone: a biometric answer arriving after the lock page opens adds its button", async () => {
  const app = await open("./LockPagesDemo.tsx", { host: { params: { page: "lock", biometric: "none", auto: false } } });
  expect(app.shows("id:lock-biometric")).toBe(false);
  await app.press("id:fx-face");
  await app.waitFor("id:lock-biometric", { timeout: 5000 });
  expect(app.texts()).toContain("Unlock with Face ID");
});

test("phone: the interface's client switch decides whether Client sign-in is offered", async () => {
  const off = await open("./LockPagesDemo.tsx", { host: { params: { page: "lock", biometric: "none", client: false } } });
  expect(off.texts()).not.toContain("Client sign-in");
  expect(off.shows("id:lock-client-sign-in")).toBe(false);
  const on = await open("./LockPagesDemo.tsx", { host: { params: { page: "lock", biometric: "none", client: true } } });
  expect(on.texts()).toContain("Client sign-in");
  expect(on.shows("id:lock-client-sign-in")).toBe(true);
});

test("phone: a lost device store cannot enter client sign-in, so the link is hidden", async () => {
  const app = await open("./LockPagesDemo.tsx", { host: { params: { page: "lock", biometric: "none", lost: true, client: true } } });
  expect(app.texts()).toContain("This device's lock can't be read. Sign out and sign in again, or write to support@buwiz.com.");
  expect(app.shows("id:lock-client-sign-in")).toBe(false);
  expect(app.texts()).not.toContain("Client sign-in");
});

test("desktop: wrong PIN, wait and lost store states come only from the interface", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", wrong: true, biometric: "face_id" } } });
  expect(app.texts()).toContain("Unlock with Face ID");
  await app.type("id:owner-lock-pin", "0000");
  await app.waitFor("text:Wrong PIN.");
  expect(app.value("id:owner-lock-pin")).toBe("");
  await app.press("id:fx-wait");
  await app.waitFor("text:Try again in 1:05");
  await app.press("id:fx-lost");
  await app.waitFor("text:This device's lock can't be read. Sign out and sign in again, or write to support@buwiz.com.");
});

test("desktop: every lock action calls the interface", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "touch_id", auto: false } } });
  expect(app.texts()).toContain("Unlock with Touch ID");
  await app.press("id:lock-biometric");
  await app.press("id:lock-forgot");
  await app.press("id:lock-sign-out");
  await app.press("id:lock-client-sign-in");
  await app.waitFor("text:calls: biometric,forgot,startReset,signOut,clientSignIn");
});

test("desktop: Forgot PIN shows the plain note when the owner proof is not verified", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "none", forgotVerified: false } } });
  expect(app.shows("id:lock-forgot-note")).toBe(false);
  await app.press("id:lock-forgot");
  await app.waitFor("id:lock-forgot-note");
  expect(app.texts()).toContain("The PIN reset did not go through. Try again.");
});


test("desktop: a reset that never started says so and asks to try again", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "none", forgotVerified: false, resetFails: true } } });
  await app.press("id:lock-forgot");
  await app.waitFor("id:lock-forgot-note");
  expect(app.texts()).toContain("The PIN reset did not go through. Try again.");
});

test("desktop: a started email reset reuses the code boxes and only verified opens the reset", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "none", forgotVerified: false, resetCode: true } } });
  await app.press("id:lock-forgot");
  await app.waitFor("id:lock-reset-code");
  expect(app.texts()).toContain("We sent a 6-digit reset code to an•••@example.com");
  expect(app.shows("id:lock-forgot-note")).toBe(false);
  await app.type("id:lock-reset-code", "246810");
  await app.waitFor("text:calls: forgot,startReset,verifyReset 246810");
  expect(app.shows("id:lock-reset-code")).toBe(false);
});

test("desktop: a wrong reset code shows plain words and never touches the old PIN boxes", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "none", forgotVerified: false, resetCode: true, resetWrong: true } } });
  await app.press("id:lock-forgot");
  await app.waitFor("id:lock-reset-code");
  await app.type("id:lock-reset-code", "000000");
  await app.waitFor("text:That code is not right.");
  expect(app.shows("id:owner-lock-pin")).toBe(true);
  expect(app.value("id:owner-lock-pin")).toBe("");
});


test("desktop: an expired reset code leaves the owner PIN path in place", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "none", forgotVerified: false, resetCode: true, resetExpired: true } } });
  await app.press("id:lock-forgot");
  await app.waitFor("id:lock-reset-code");
  await app.type("id:lock-reset-code", "000000");
  await app.waitFor("text:That reset code has expired. Ask for a new one.");
  expect(app.shows("id:owner-lock-pin")).toBe(true);
  expect(app.value("id:owner-lock-pin")).toBe("");
});

test("desktop: Forgot PIN keeps the note closed when the owner proof is verified", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "none", forgotVerified: true } } });
  await app.press("id:lock-forgot");
  await app.waitFor("text:calls: forgot");
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(app.shows("id:lock-forgot-note")).toBe(false);
});

test("desktop: Set PIN mismatch is shown, then matching PINs call set once", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "set" } } });
  expect(app.texts()).toContain("Set a PIN for this device");
  await app.type("id:set-pin-first", "1234");
  await app.type("id:set-pin-again", "1235");
  await app.waitFor("text:The PINs don't match. Try again.");
  await app.type("id:set-pin-first", "1234");
  await app.type("id:set-pin-again", "1234");
  await app.press("id:set-pin-done");
  await app.waitFor("text:calls: set");
  expect(app.value("id:set-pin-first")).toBe("");
  expect(app.value("id:set-pin-again")).toBe("");
});

test("desktop: a refused set clears both entries and shows the store's sentence", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "set", refuseSet: true } } });
  await app.type("id:set-pin-first", "1234");
  await app.type("id:set-pin-again", "1234");
  await app.press("id:set-pin-done");
  await app.waitFor("id:set-pin-error");
  expect(app.texts()).toContain("Unlock with your current PIN first.");
  expect(app.value("id:set-pin-first")).toBe("");
  expect(app.value("id:set-pin-again")).toBe("");
});


test("desktop: the biometric offer uses the issue's warning and answers Yes or Not now", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "offer", biometric: "touch_id" } } });
  expect(app.texts()).toContain("Anyone whose face or fingerprint is set up on this device can unlock Buwiz Forms.");
  expect(app.texts()).not.toContain("000-123-453");
  expect(app.texts()).not.toContain("an@example.com");
  await app.press("id:biometric-offer-yes");
  await app.waitFor("text:calls: biometricYes");
  await app.press("id:biometric-offer-not-now");
  await app.waitFor("text:calls: biometricYes,biometricNotNow");
});


test("desktop: the Windows Hello offer says Hello may accept its own PIN", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "offer", biometric: "windows_hello" } } });
  expect(app.texts()).toContain("Anyone whose face or fingerprint is set up on this device can unlock Buwiz Forms. Windows Hello may accept its own PIN.");
});

test("desktop: the lock page asks for an available biometric once by itself, with the PIN still shown", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "windows_hello" } } });
  await app.waitFor("text:calls: biometric");
  expect(app.shows("id:owner-lock-pin")).toBe(true);
  expect(app.texts()).toContain("Unlock with Windows Hello");
});

test("desktop: the Windows Hello automatic prompt does not repeat on a rerender of the same lock appearance", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "windows_hello", wrong: true } } });
  await app.waitFor("text:calls: biometric");
  await app.type("id:owner-lock-pin", "0000");
  await app.waitFor("text:Wrong PIN.");
  await new Promise((resolve) => setTimeout(resolve, 100));
  expect(app.texts()).toContain("calls: biometric,verify");
  expect(app.texts()).not.toContain("calls: biometric,biometric,verify");
});

test("desktop: windows hello label is the interface's label", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", biometric: "windows_hello" } } });
  expect(app.texts()).toContain("Unlock with Windows Hello");
});

test("masking never renders a full email or TIN-shaped local part", async () => {
  const app = await open("./LockPagesDemo.tsx", { host: { params: { page: "lock", account: "00012345300000@example.com" } } });
  expect(app.texts()).toContain("00•••@example.com");
  expect(app.texts()).not.toContain("00012345300000@example.com");
});

test("maskAccount always renders two letters, bullets, and the domain", () => {
  expect(maskAccount("juana.santos@example.com")).toBe("ju•••@example.com");
  expect(maskAccount("00012345300000@example.com")).toBe("00•••@example.com");
  expect(maskAccount("an•••@example.com")).toBe("an•••@example.com");
});

test("desktop: the PIN entry reopens when the store's wait reaches zero", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", wait: 2 } } });
  await app.waitFor("text:Try again in 0:02");
  await app.press("id:fx-lock");
  await app.waitFor("id:owner-lock-pin");
});

test("desktop: a read failure during the check says to try again, never Wrong PIN (#1056)", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", retry: true } } });
  await app.type("id:owner-lock-pin", "0000");
  await app.waitFor("text:The lock could not be read just then. Try again.", { timeout: 5000 });
  expect(app.texts()).not.toContain("Wrong PIN.");
  expect(app.shows("id:owner-lock-error")).toBe(false);
});

test("desktop: the client-ended line tells an authenticator-code owner what comes next (#1056)", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", clientEnded: true, totp: true } } });
  await app.type("id:owner-lock-pin", "000000");
  await app.waitFor("id:owner-lock-client-ended", { timeout: 5000 });
  expect(app.texts()).toContain("Client sign-in ended. Enter your authenticator code, then the owner PIN, to unlock.");
  expect(app.texts()).not.toContain("Client sign-in ended. Enter the owner PIN again to unlock.");
});

test("desktop: the client-ended line for a PIN-only owner still says to enter the owner PIN again", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "lock", clientEnded: true } } });
  await app.type("id:owner-lock-pin", "0000");
  await app.waitFor("text:Client sign-in ended. Enter the owner PIN again to unlock.", { timeout: 5000 });
});

test("desktop: the first-owner-PIN proof page shows only existing proofs and accepts the recovery key", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "prove", recoveryKey: true, deviceProof: true } } });
  expect(app.texts()).toContain("Prove this older data is yours");
  expect(app.texts()).toContain("It was locked before it was moved here. Prove it is yours once, then choose this device’s PIN.");
  expect(app.shows("id:first-pin-proof-key")).toBe(true);
  expect(app.shows("id:first-pin-proof-device")).toBe(true);
  expect(app.texts()).not.toContain("Client sign-in");
  await app.type("id:first-pin-proof-key", "0000-0000-0000-0000");
  await app.press("id:first-pin-proof-key-go");
  await app.waitFor("text:That recovery key does not match.");
  await app.clear("id:first-pin-proof-key");
  await app.type("id:first-pin-proof-key", "AAAA-BBBB-CCCC-DDDD");
  await app.press("id:first-pin-proof-key-go");
  await app.waitFor("text:calls: useRecoveryKey 0000-0000-0000-0000,useRecoveryKey AAAA-BBBB-CCCC-DDDD");
});

test("desktop: an unverified device proof on the first-owner-PIN page says so and keeps the other ways", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "prove", deviceProof: true } } });
  await app.press("id:first-pin-proof-device");
  await app.waitFor("id:first-pin-proof-note", { timeout: 5000 });
  expect(app.texts()).toContain("This device’s login did not verify. Use another way below.");
  expect(app.shows("id:first-pin-proof-email")).toBe(true);
  expect(app.shows("id:first-pin-proof-sign-in-again")).toBe(true);
});

test("desktop: when reset is unavailable the proof page still offers signing in again", async () => {
  const app = await open("./LockPagesDemo.tsx", { ...WIDE, host: { params: { page: "prove" } } });
  expect(app.shows("id:first-pin-proof-key")).toBe(false);
  expect(app.shows("id:first-pin-proof-device")).toBe(false);
  await app.press("id:first-pin-proof-email");
  await app.waitFor("id:first-pin-proof-note");
  expect(app.texts()).toContain("The email proof is not available right now. If this device is offline, connect it and try again, or sign in again below.");
  await app.press("id:first-pin-proof-sign-in-again");
  await app.waitFor("text:calls: startReset,signOut");
});
