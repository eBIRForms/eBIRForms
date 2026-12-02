// In a client session the owner lock is a boundary, not an owner-recovery page:
// Forgot PIN is not offered at all. The account-proof reset path is host-tested in bir-app-api.
import { expect, open, test } from "nsh/test";
import { ENTRY, PARAMS, signInAsClient } from "./clientSessionBitFixture";

test("desktop: a client session's owner lock never offers Forgot PIN", async () => {
  const app = await open(ENTRY, {
    width: 1440,
    height: 900,
    platform: "macos",
    host: { params: { ...PARAMS, ownerRoom: true, ownerPinSet: true, ownerPin: "1234", ownerLocked: false } },
  });
  await signInAsClient(app);
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page", { timeout: 5000 });
  expect(app.shows("id:lock-forgot")).toBe(false);
  expect(app.shows("id:lock-sign-out")).toBe(true);
  await app.type("id:owner-lock-pin", "1234");
  await app.waitFor("id:frame", { timeout: 5000 });
}, 30_000);
