// #942: the desktop host must not mistake its own sign-in cover for a server-ended Buwiz sign-in.
// DesktopDemo is the shell harness with DesktopHost mounted: the shell-chrome poll is the path under test.
import { expect, open, test } from "nsh/test";

const ENTRY = "../../DesktopDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const };
const OWNER_ROOM = { solo: true, second: true, ownerRoom: true, ownerPinSet: true, ownerPin: "1234", clientHandoff: true };

test("desktop shell: owner lock then Client sign-in shows the TIN PIN page and it stays", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: OWNER_ROOM } });
  await app.waitFor("id:sidebar", { timeout: 5000 });
  // Let the desktop poll see the filing chrome once; the failure was the next close being read as sign-out.
  await app.wait(300);
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  await app.press("id:lock-client-sign-in");
  await app.waitFor("id:sign-in", { timeout: 5000 });
  expect(app.shows("id:auth-tin")).toBe(true);
  expect(app.shows("id:gate-start")).toBe(false);
  await app.wait(600);
  expect(app.shows("id:sign-in")).toBe(true);
  expect(app.shows("id:auth-tin")).toBe(true);
  expect(app.shows("id:gate-start")).toBe(false);
}, 30_000);

test("desktop shell: owner Log out with client hand-off on locks the app and it stays", async () => {
  const app = await open(ENTRY, { ...WIDE, host: { params: { ...OWNER_ROOM, adminPin: "1234" } } });
  await app.waitFor("id:sign-in", { timeout: 5000 });
  await app.type("id:auth-tin", "000123453");
  await app.type("id:auth-tp-pin", "1234");
  await app.waitFor("id:sidebar", { timeout: 5000 });
  await app.wait(300);
  await app.press("id:account-row");
  await app.waitFor("id:menu-logout", { timeout: 5000 });
  await app.press("id:menu-logout");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:owner-lock-pin")).toBe(true);
  expect(app.shows("id:sign-in")).toBe(false);
  await app.wait(600);
  expect(app.shows("id:owner-lock-page")).toBe(true);
  expect(app.shows("id:owner-lock-pin")).toBe(true);
  expect(app.shows("id:sign-in")).toBe(false);
}, 30_000);
