// Client sign-in over the demo taxpayer (Juana Santos): the TIN and PIN checks, the host's wrong-code backoff,
// Lock app and Log out, and "Open without signing in" when the legacy database has no code.
import { expect, open, test } from "nsh/test";

const ENTRY = "../../AuthDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const };
const CLIENT = { demo: true, second: true, mode: "helpdesk" as const, adminPin: "1234", pins: { "000123453": "4321" }, readout: true };

test("phone: a client's TIN and PIN sign in; wrong ones say why and clear the cells", async () => {
  const app = await open(ENTRY, { host: { params: CLIENT } });
  await app.waitFor("id:auth-card");
  expect(app.texts()).toContain("Enter your TIN and your PIN.");
  expect(app.shows("id:frame")).toBe(false);
  await app.press("id:auth-submit");
  await app.waitFor("text:Type all 9 digits of the TIN.");
  await app.type("id:auth-tin", "000123453");
  await app.press("id:auth-submit");
  await app.waitFor("text:Type all 4 digits of the PIN.");
  await app.type("id:auth-tp-pin", "9999");
  await app.waitFor("text:Wrong TIN or PIN. Try again.");
  expect(app.value("id:auth-tp-pin")).toBe("");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame");
  await app.waitFor("text:session: taxpayer 000123453");
});

test("desktop: the TIN is nine cells in three groups; the ninth digit moves the keys to the PIN and Backspace in an empty PIN moves them back", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: CLIENT } });
  await app.waitFor("id:auth-card");
  expect(app.shows("id:auth-tin-dash-1")).toBe(true);
  expect(app.shows("id:auth-tin-dash-2")).toBe(true);
  expect(app.shows("id:auth-tin-dash-3")).toBe(false);
  await app.type("id:auth-tin", "000-123-453");
  expect(app.value("id:auth-tin")).toBe("000123453");
  await app.keyboard.press("4");
  await app.keyboard.press("3");
  expect(app.value("id:auth-tp-pin")).toBe("43");
  await app.keyboard.press("backspace");
  await app.keyboard.press("backspace");
  expect(app.value("id:auth-tp-pin")).toBe("");
  await app.keyboard.press("backspace");
  await app.keyboard.press("7");
  expect(app.value("id:auth-tp-pin")).toBe("");
  expect(app.value("id:auth-tin")).toBe("000123453");
  await app.keyboard.press("backspace");
  expect(app.value("id:auth-tin")).toBe("00012345");
  await app.keyboard.press("3");
  expect(app.value("id:auth-tin")).toBe("000123453");
  await app.keyboard.press("4");
  expect(app.value("id:auth-tp-pin")).toBe("4");
});

test("desktop: six wrong PINs start the host's wait, which even the right PIN waits out", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: CLIENT } });
  await app.waitFor("id:auth-card");
  await app.type("id:auth-tin", "000123453");
  for (let i = 0; i < 5; i++) {
    await app.type("id:auth-tp-pin", "0000");
    await app.waitFor("text:Wrong TIN or PIN. Try again.");
  }
  await app.type("id:auth-tp-pin", "0000");
  await app.waitFor("text:/^Too many wrong tries\. Try again in /");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("text:/^Too many wrong tries\. Try again in /");
  expect(app.shows("id:frame")).toBe(false);
});

test("desktop: taxpayer, no-PIN and unknown-TIN answers never enumerate profiles", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: CLIENT } });
  await app.waitFor("id:auth-card");
  await app.type("id:auth-tin", "000111225");
  await app.type("id:auth-tp-pin", "1111");
  await app.waitFor("text:Wrong TIN or PIN. Try again.");
  await app.clear("id:auth-tin");
  await app.type("id:auth-tin", "000111226");
  await app.type("id:auth-tp-pin", "1111");
  await app.waitFor("text:Wrong TIN or PIN. Try again.");
});

test("desktop: Lock app and Log out bring client sign-in back", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: CLIENT } });
  await app.waitFor("id:auth-card");
  await app.type("id:auth-tin", "000123453");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame");
  await app.keyboard.press("mod+l");
  await app.waitFor("id:auth-card");
  expect(app.shows("id:auth-tp-pin")).toBe(true);
  expect(app.texts()).toContain("session: open");
  await app.type("id:auth-tin", "000123453");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame");
  await app.press("id:account-row");
  await app.press("id:menu-logout");
  await app.waitFor("id:auth-card");
  await app.waitFor("text:Signed out.");
});

test("desktop: the account lock leaves a focused amount first, and unlocking holds it", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { gate: true, demo: true, mode: "solo", firstRun: false, signOut: true, readout: false, years: true, open2551Q: true } } });
  const unlock = async () => {
    await app.waitFor("id:gate-start", { timeout: 15_000 });
    await app.press("id:gate-start-continue");
    await app.waitFor("id:gate-email-page");
    await app.clear("id:gate-email");
    await app.type("id:gate-email", "juana@example.com");
    await app.press("id:gate-continue");
    await app.waitFor("id:gate-code-page", { timeout: 15_000 });
    await app.type("id:gate-code-boxes", "246810");
    await app.waitFor("id:frame", { timeout: 15_000 });
  };
  await unlock();
  await app.press("id:demo-open-2551q");
  await app.waitFor("text:BIR Form 2551Q", { timeout: 15_000 });
  const box = "id:fp-frm2551Qv2018:txt15";
  for (let i = 0; i < 30 && !app.shows(box); i++) await app.scroll("id:form-scroll", 700).catch(() => {});
  await app.waitFor(box, { timeout: 10_000 });
  await app.clear(box);
  await app.type(box, "500.25");
  await app.press("id:demo-sign-out");
  await app.waitFor("id:gate-start", { timeout: 10_000 });
  // Before the gate takes the keys, the account lock itself has already put the typed amount in the return.
  await app.waitFor("text:/txt15 probe: 500\.25 · txt15 fill: unlocked/", { timeout: 8_000 });
  await unlock();
  await app.waitFor(box, { timeout: 10_000 });
  expect(app.value(box)).toBe("500.25");
}, 60_000);

test("phone: with no legacy code the sign-in offers Open without signing in, and Lock app says to set a PIN first", async () => {

  const app = await open(ENTRY, { host: { params: { demo: true, mode: "solo", lock: true, readout: true } } });
  await app.waitFor("id:auth-card");
  await app.press("id:auth-open");
  await app.waitFor("id:frame");
  await app.keyboard.press("mod+l");
  await app.waitFor("text:Set your PIN in Settings first. With no PIN there is nothing to sign back in with.");
  expect(app.shows("id:frame")).toBe(true);
});
