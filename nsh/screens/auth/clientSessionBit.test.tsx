// The client-session bit end to end (#538): signing in as a taxpayer client makes the data host itself refuse
// to add a tax profile; signing out clears the bit; locking does not (the same client is still signed in behind
// the lock). The probe is a create the validation alone would refuse (the TIN's check digit is wrong), run by
// the fixture's button inside the app's own engine: "refused" is the host's client-session sentence exactly.
import { expect, open, test } from "nsh/test";
import { bir } from "../../bir";

const ENTRY = "../../AuthDemo.tsx";
const PARAMS = { demo: true, mode: "helpdesk", adminPin: "1234", pins: { "000123453": "4321" }, readout: true, probe: true };

type App = Awaited<ReturnType<typeof open>>;

async function signInAsClient(app: App) {
  await app.waitFor("id:auth-card");
  await app.type("id:auth-tin", "000123453");
  await app.type("id:auth-tp-pin", "4321");
  await app.waitFor("id:frame");
}

async function probe(app: App): Promise<void> {
  await app.press("id:demo-probe-create");
}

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
});

test("the general bir object does not carry set_client_session: the frame alone writes the bit", () => {
  expect("set_client_session" in bir).toBe(false);
});
