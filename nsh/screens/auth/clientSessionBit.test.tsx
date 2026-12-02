// The host client-sign-in record end to end (#538, #757): signing in as a taxpayer client makes the data host itself refuse
// to add a tax profile; signing out alone never clears it; locking does not either. Verified owner proof clears it.
// The probe is a create the validation alone would refuse (the TIN's check digit is wrong), run by
// the fixture's button inside the app's own engine: "refused" is the host's client-session sentence exactly.
import { expect, open, test } from "nsh/test";
import { bir } from "../../bir";
import { ENTRY, PARAMS, probe, signInAsClient } from "./clientSessionBitFixture";

test("phone: client sign-in sets the host client bit and only owner proof clears it", async () => {
  const app = await open(ENTRY, { host: { params: PARAMS } });
  await probe(app);
  await app.waitFor("text:probe: other");

  await signInAsClient(app);
  await probe(app);
  await app.waitFor("text:probe: refused");

  // A lock is not a sign-out: behind it the same client is still signed in, so the host still refuses.
  await app.press("id:nb-avatar");
  await app.waitFor("id:nb-menu-lock");
  await app.press("id:nb-menu-lock");
  await app.waitFor("id:auth-card");
  await app.waitFor("text:probe: not run");
  await probe(app);
  await app.waitFor("text:probe: refused");

  // Signing back in as the same client changes nothing.
  await signInAsClient(app);
  await probe(app);
  await app.waitFor("text:probe: refused");

  // Signing out alone must not clear the host record: the client bit survives until owner proof.
  await app.press("id:nb-avatar");
  await app.waitFor("id:nb-menu-logout");
  await app.press("id:nb-menu-logout");
  await app.waitFor("id:auth-card");
  await probe(app);
  await app.waitFor("text:probe: refused");

  // The help-desk admin's verified PIN is owner proof: it clears the record before the admin session starts.
  await app.type("id:auth-tin", "000000000");
  await app.type("id:auth-tp-pin", "1234");
  await app.waitFor("id:frame");
  await probe(app);
  await app.waitFor("text:probe: other");
});


test("the general bir object carries no taxpayer-session writer: the frame alone uses the door", () => {
  expect("set_client_session" in bir).toBe(false);
  expect("begin_taxpayer_session" in bir).toBe(false);
  expect("end_taxpayer_session" in bir).toBe(false);
});
