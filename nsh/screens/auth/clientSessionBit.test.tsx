// The host client-sign-in record end to end (#538, #757): signing in as a taxpayer client makes the data host itself refuse
// to add a tax profile; signing out alone never clears it; locking does not either. Verified owner proof clears it.
// The probe is a create the validation alone would refuse (the TIN's check digit is wrong), run by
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

test("phone: a failed end write cannot clear the client record without owner proof", async () => {
  const app = await open(ENTRY, { host: { params: { ...PARAMS, clientFalseWriteFails: true } } });
  await signInAsClient(app);

  await app.press("id:nb-avatar");
  await app.waitFor("id:nb-menu-logout");
  await app.press("id:nb-menu-logout");
  await app.waitFor("id:auth-card");
  await probe(app);
  await app.waitFor("text:probe: refused");

  await app.type("id:auth-tin", "000000000");
  await app.type("id:auth-tp-pin", "1234");
  await app.waitFor("id:frame");
  await probe(app);
  await app.waitFor("text:probe: other");
});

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

test("the general bir object carries no taxpayer-session writer: the frame alone uses the door", () => {
  expect("set_client_session" in bir).toBe(false);
  expect("begin_taxpayer_session" in bir).toBe(false);
  expect("end_taxpayer_session" in bir).toBe(false);
});
