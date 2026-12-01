import { expect, open, test } from "nsh/test";
import { ENTRY, PARAMS, probe, signInAsClient } from "./clientSessionBitFixture";

test("phone: a refused start after a wrong PIN shows the refusal, not the stale error", async () => {
  const app = await open(ENTRY, { host: { params: { ...PARAMS, clientWriteFails: true } } });
  await app.waitFor("id:auth-card");
  await app.type("id:auth-tin", "000123453");
  await app.type("id:auth-tp-pin", "9999");
  await app.waitFor("text:Wrong TIN or PIN. Try again.");
  // The correct PIN follows, and the TRUE write fails: the refusal replaces the stale error.
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("text:The client sign-in could not be recorded, so the session did not start. Try again.");
  expect(app.texts().some((t) => t.includes("Wrong TIN or PIN"))).toBe(false);
});

