import { expect, open, test } from "nsh/test";
import { ENTRY, PARAMS, probe, signInAsClient } from "./clientSessionBitFixture";

test("phone: a failed false write on the owner path settles before the owner acts", async () => {
  const app = await open(ENTRY, { host: { params: { ...PARAMS, clientFalseWriteFails: true } } });
  await signInAsClient(app);

  // Signing out writes FALSE once and fails; the settle writes it again right away,
  // so the owner never acts while the host still holds TRUE.
  await app.press("id:nb-avatar");
  await app.waitFor("id:nb-menu-logout");
  await app.press("id:nb-menu-logout");
  await app.waitFor("id:auth-card");
  await app.waitFor("text:false writes: 2");
  await probe(app);
  await app.waitFor("text:probe: other");
});

