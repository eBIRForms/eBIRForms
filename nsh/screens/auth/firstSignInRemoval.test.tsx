// #530: the account sign-in path has no first-launch choice, admin-TIN, authenticator or recovery-key surface.
import { expect, open, test } from "nsh/test";

const ENTRY = "../../AuthDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const };

test("desktop: no first-launch choice, admin PIN setup, or recovery-key setup stands in the sign-in path", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { readout: true } } });
  await app.wait(300);
  expect(app.shows("id:setup-card")).toBe(false);
  expect(app.shows("id:setup-pin-card")).toBe(false);
  expect(app.shows("id:setup-key-card")).toBe(false);
  expect(app.texts()).not.toContain("Who will use eBIRForms on this computer?");
  expect(app.texts()).not.toContain("Choose the admin PIN");
  expect(app.texts()).not.toContain("Write down your recovery key");
});


test("desktop: client sign-in is TIN and PIN only, with no admin, authenticator, recovery-key or Forgot-PIN surface", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { demo: true, mode: "helpdesk", adminPin: "1234", pins: { "000123453": "4321" }, readout: true } } });
  await app.waitFor("id:auth-card");
  expect(app.shows("id:auth-tin")).toBe(true);
  expect(app.shows("id:auth-tp-pin")).toBe(true);
  expect(app.shows("id:auth-method")).toBe(false);
  expect(app.shows("id:auth-forgot")).toBe(false);
  expect(app.shows("id:auth-tp-totp")).toBe(false);
  expect(app.shows("id:auth-recovery")).toBe(false);
  expect(app.shows("id:auth-admin-pin")).toBe(false);
  expect(app.shows("id:auth-admin-totp")).toBe(false);
  expect(app.shows("id:auth-mac-login")).toBe(false);
  expect(app.texts()).not.toContain("000-000-000");
  expect(app.texts()).not.toContain("Authenticator code");
  expect(app.texts()).not.toContain("Recovery key");
  expect(app.texts()).not.toContain("Forgot PIN?");
});
