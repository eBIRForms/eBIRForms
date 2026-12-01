import { expect, open, test } from "nsh/test";
import { ENTRY, PARAMS, probe, signInAsClient } from "./clientSessionBitFixture";

test("phone: a refused admin override shows no opened-by-the-admin toast", async () => {
  const app = await open(ENTRY, { host: { params: { ...PARAMS, clientWriteFails: true } } });
  await app.waitFor("id:auth-card");
  await app.press("id:auth-forgot");
  await app.type("id:auth-tin", "000123453");
  await app.type("id:auth-admin-pin", "1234");
  await app.waitFor("text:The client sign-in could not be recorded, so the session did not start. Try again.");
  await app.waitFor("text:session: open");
  // The toast belongs to a started session: a refused start never shows it.
  expect(app.texts().some((t) => t.includes("Opened by the admin"))).toBe(false);
});
