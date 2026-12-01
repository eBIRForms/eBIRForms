import { expect, open, test } from "nsh/test";
import { ENTRY, PARAMS, probe, signInAsClient } from "./clientSessionBitFixture";

test("phone: a client sign-in whose host write fails does not start", async () => {
  const app = await open(ENTRY, { host: { params: { ...PARAMS, clientWriteFails: true, clientRoute: "new_taxpayer" } } });
  await app.waitFor("id:auth-card");
  await app.type("id:auth-tin", "000123453");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("text:The client sign-in could not be recorded, so the session did not start. Try again.");
  await app.waitFor("text:session: open");
  await app.waitFor("text:canAdd: false");
  expect(app.shows("id:frame")).toBe(false);

  // The create entry stays refused behind the sign-in card: no taxpayer session exists to reach it.
  await app.press("id:demo-client-route");
  await app.waitFor("id:auth-card");
  expect(app.shows("id:new-tp")).toBe(false);
  expect(app.shows("id:frame")).toBe(false);

  // The typed TIN survives the refusal: "Try again" is one press, not retyping everything.
  expect(app.value("id:auth-tin")).toBe("000123453");

  // The settle write landed: the host bit is false, so the probe reaches validation again.
  await probe(app);
  await app.waitFor("text:probe: other");

  // Signing in again starts the session: the one-shot write failure is spent.
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame");
  await app.waitFor("text:session: taxpayer 000123453");
});

