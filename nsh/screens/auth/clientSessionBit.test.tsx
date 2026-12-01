// The client-session bit end to end (#538). Scope-using cases are separate files: the host truth survives the
// frame bit by design, so one scratch file cannot reset it for the next case.
import { expect, open, test } from "nsh/test";
import { bir } from "../../bir";
import { ENTRY, PARAMS, probe, signInAsClient } from "./clientSessionBitFixture";

test("phone: client sign-in sets the host client bit, sign-out clears it, and lock keeps it", async () => {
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

  // Signing out ends it: the host reaches validation again.
  await app.press("id:nb-avatar");
  await app.waitFor("id:nb-menu-logout");
  await app.press("id:nb-menu-logout");
  await app.waitFor("id:auth-card");
  await probe(app);
  await app.waitFor("text:probe: other");
});


test("the general bir object does not carry set_client_session: the frame alone writes the bit", () => {
  expect("set_client_session" in bir).toBe(false);
});
