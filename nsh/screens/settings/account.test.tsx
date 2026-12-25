// Settings > Account at phone size and at desktop size: the Buwiz account (its one row, Sign out of Buwiz with its question, Sign in
// showing the gate; the sign-in pages are the gate's only, screens/auth/gate.test.tsx), the profile on this device (who is signed
// in, its pencils), Google, and Security (PIN, authenticator, recovery key) for the owner, a help desk's admin and a taxpayer. Against a scratch database with the demo taxpayer (SettingsDemo.tsx).
import { type App, expect, test } from "nsh/test";
import { totpCode } from "../auth/testTotp";
import { calls, expectTexts, openSettings, SIZES, state, WIDE } from "./testing";

const ready = "id:settings-security";

test("desktop: Settings > Security offers Windows Hello and its switch asks the host once", async () => {
  const app = await openSettings(WIDE, { solo: true, biometric: "windows_hello" }, "account");
  await app.waitFor("id:settings-biometric", { timeout: 5000 });
  expectTexts(app, ["Windows Hello", "Anyone whose face or fingerprint is set up on this device can unlock Buwiz Forms. The PIN stays as the fallback."]);
  expect(app.shows("id:settings-biometric-switch")).toBe(true);
  await app.press("id:settings-biometric-switch");
  await app.waitUntil(() => calls(app).includes("set_owner_biometrics true"), { timeout: 5000 });
  expect(calls(app).filter((call) => call === "set_owner_biometrics true")).toEqual(["set_owner_biometrics true"]);
}, 30_000);

/**
 * The fixture's host calls with the shell's validation noise removed: the shell validates the sign-in on a 5 s tick
 * (shell/app.ts), so past 5 s an extra `cloud_account_refresh` can land anywhere in the list on a slow machine. The
 * first refresh (the account card's own check as it opens) is kept; every later one is the watch's.
 */
function callsWithoutValidationNoise(app: App): string[] {
  let refreshes = 0;
  return calls(app).filter((call) => {
    if (call !== "cloud_account_refresh") return true;
    refreshes += 1;
    return refreshes === 1;
  });
}

test("desktop: after a sign-out and a new sign-in, opening Account checks that sign-in with the server again", async () => {
  const app = await openSettings(WIDE, { cloud: "in", solo: true }, "account");
  await app.waitFor(ready);
  await app.waitUntil(() => calls(app).includes("cloud_account_refresh"), { timeout: 15000 });
  expect(callsWithoutValidationNoise(app).filter((call) => call === "cloud_account_refresh")).toHaveLength(1);
  await app.press("id:settings-account-sign-out");
  await app.waitFor("id:settings-sign-out-yes");
  await app.press("id:settings-sign-out-yes");
  await app.waitFor("id:gate-start");
  await app.press("id:gate-start-continue");
  await app.waitFor("id:gate-email-page");
  await app.type("id:gate-email", "juana@example.com");
  await app.press("id:gate-continue");
  await app.waitFor("id:gate-code-boxes");
  await app.type("id:gate-code-boxes", "246810");
  await app.waitFor("id:frame", { timeout: 15000 });
  await app.keyboard.press("mod+,");
  await app.waitFor("id:settings-nav-account", { timeout: 15000 });
  await app.press("id:settings-nav-account");
  await app.waitFor(ready, { timeout: 15000 });
  await app.waitUntil(() => calls(app).filter((call) => call === "cloud_account_refresh").length === 2, { timeout: 5000 });
}, 90_000);

for (const { name, size } of SIZES) {
  const device = name === "phone" ? "this device" : "this computer";
  const profileHeading = name === "phone" ? "Profile on this device" : "Profile on this computer";
  test(`${name}: the Buwiz account row signed in: the email and "Sign out of Buwiz"; the saved sign-in is checked once as the card opens`, async () => {
    const app = await openSettings(size, { cloud: "in", solo: true }, "account");
    await app.waitFor(ready);
    await app.waitUntil(() => calls(app).includes("cloud_account_refresh"), { timeout: 15000 });
    expectTexts(app, ["Buwiz account", "juana@example.com", "Sign out of Buwiz"]);
    expect(app.shows("id:settings-account-delete-button")).toBe(true);
    expect(app.shows("id:settings-account-sign-in")).toBe(false);
    // No sign-in page inside Settings.
    for (const gone of ["Prepare, file and print your BIR returns.", "Continue with email", "Enter your email", "Check your email"]) expect(app.texts()).not.toContain(gone);
  }, 60_000);

  test(`${name}: Refresh under Tax profiles asks the account again`, async () => {
    const app = await openSettings(size, { cloud: "in", solo: true, tinsfake: true }, "account");
    await app.waitFor(ready);
    await app.waitFor("id:settings-account-profiles-refresh");
    const before = calls(app).filter((call) => call === "account_tins(0)").length;
    await app.press("id:settings-account-profiles-refresh");
    await app.waitUntil(() => calls(app).filter((call) => call === "account_tins(0)").length > before, { timeout: 5000 });
    await app.waitFor("text:Done — 0 profiles read.");
  }, 30_000);

  test(`${name}: Refresh under Tax profiles shows the read's failure next to the button`, async () => {
    const app = await openSettings(size, { cloud: "in", solo: true, tinsfake: "error" }, "account");
    await app.waitFor("id:settings-account-profiles-refresh");
    await app.press("id:settings-account-profiles-refresh");
    await app.waitFor("text:The account server could not be reached.");
    expect(app.shows("id:settings-account-profiles-result")).toBe(true);
  }, 30_000);

  test(`${name}: a stale Tax profiles answer is not reported as a successful refresh`, async () => {
    const app = await openSettings(size, { cloud: "in", solo: true, tinsfake: "stale" }, "account");
    await app.waitFor("id:settings-account-profiles-refresh");
    await app.press("id:settings-account-profiles-refresh");
    await app.waitFor("text:Could not reach Buwiz; showing the last list");
    expect(app.texts()).not.toContain("Done — 0 profiles read.");
  }, 30_000);

  test(`${name}: a Tax profiles sync failure is shown next to Refresh`, async () => {
    const app = await openSettings(size, { cloud: "in", solo: true, tinsfake: "sync_error" }, "account");
    await app.waitFor("id:settings-account-profiles-refresh");
    await app.press("id:settings-account-profiles-refresh");
    await app.waitFor("text:A synced profile could not be written.");
    expect(app.texts()).not.toContain("Done — 0 profiles read.");
  }, 30_000);

  test(`${name}: an incomplete Tax profiles answer is not reported as a successful refresh`, async () => {
    const app = await openSettings(size, { cloud: "in", solo: true, tinsfake: "incomplete" }, "account");
    await app.waitFor("id:settings-account-profiles-refresh");
    await app.press("id:settings-account-profiles-refresh");
    await app.waitFor("text:The Buwiz list may be incomplete; showing what was read.");
    expect(app.texts()).not.toContain("Done — 0 profiles read.");
  }, 30_000);

  test(`${name}: Sign out of Buwiz asks once: Cancel changes nothing; confirming signs out and shows the gate`, async () => {
    const app = await openSettings(size, { cloud: "in", solo: true }, "account");
    await app.waitFor(ready);
    await app.waitUntil(() => calls(app).includes("cloud_account_refresh"), { timeout: 15000 });
    await app.press("id:settings-account-sign-out");
    await app.waitFor("id:settings-sign-out-confirm");
    const sentence = `You will go back to the sign-in page. Your drafts and returns stay on ${device}.`;
    expect(app.texts()).toContain(sentence);
    expect(app.shows("id:settings-sign-out-yes")).toBe(true);
    expect(app.texts()).toContain("Cancel");
    await app.press("id:settings-sign-out-cancel");
    await app.waitFor("id:settings-sign-out-confirm", { state: "gone" });
    expect(callsWithoutValidationNoise(app)).toEqual(["cloud_account_refresh"]);
    expect(state(app)).toContain("cloudLocked=false");
    await app.press("id:settings-account-sign-out");
    await app.waitFor("id:settings-sign-out-yes");
    await app.press("id:settings-sign-out-yes");
    await app.waitFor("text:/cloudLocked=true/");
    await app.waitFor("id:gate-start");
    // The gate can be up before the host's close is recorded: wait for the call itself, not a moment in time.
    await app.waitUntil(() => calls(app).includes("cloud_account_session_closed"), { timeout: 15000 });
    expect(callsWithoutValidationNoise(app)).toEqual(["cloud_account_refresh", "cloud_account_sign_out", "cloud_account_session_closed"]);
  }, 60_000);

  test(`${name}: the sign-out count shows while returns wait, and the notice shows once on the sign-in page`, async () => {
    // X6: returns_waiting_count answers a plain number; the sheet counts it and the notice follows.
    const app = await openSettings(size, { cloud: "in", solo: true, waiting: 3 }, "account");
    await app.waitFor(ready);
    await app.waitUntil(() => calls(app).includes("cloud_account_refresh"), { timeout: 15000 });
    await app.press("id:settings-account-sign-out");
    await app.waitFor("id:settings-sign-out-confirm");
    await app.waitFor("id:sign-out-waiting-count");
    expect(app.texts()).toContain("3 returns are waiting to send. They send when you sign in again.");
    await app.press("id:settings-sign-out-yes");
    await app.waitFor("id:gate-start");
    await app.waitFor("id:returns-waiting-notice");
    expect(app.texts()).toContain("Returns are waiting to send on this device. They send when their account signs in again.");
    // And with nothing waiting the sheet shows no count.
    const clear = await openSettings(size, { cloud: "in", solo: true, waiting: 0 }, "account");
    await clear.waitFor(ready);
    await clear.press("id:settings-account-sign-out");
    await clear.waitFor("id:settings-sign-out-confirm");
    expect(clear.shows("id:sign-out-waiting-count")).toBe(false);
  }, 90_000);

  test(`${name}: signed out (a development state): "Not signed in to Buwiz" and Sign in, which shows the gate`, async () => {
    const app = await openSettings(size, { cloud: "out", solo: true }, "account");
    await app.waitFor(ready);
    expectTexts(app, ["Buwiz account", "Server", "Set when this app was built.", "https://buwiz.example.test", "Not signed in to Buwiz", "Sign in"]);
    expect(app.texts()).not.toContain("Not signed in.");
    expect(app.shows("id:settings-account-sign-out")).toBe(false);
    expect(app.shows("id:settings-account-delete-button")).toBe(false);
    await app.press("id:settings-account-sign-in");
    await app.waitFor("id:gate-start");
    expect(state(app)).toContain("cloudLocked=true");
    expect(app.texts()).toContain("Continue with email");
  }, 60_000);

  test(`${name}: two headings: "Buwiz account" and the profile ${name === "phone" ? "on this device" : "on this computer"}, whose line names it too`, async () => {
    const app = await openSettings(size, { cloud: "in", solo: true }, "account");
    await app.waitFor(ready);
    expectTexts(app, ["Buwiz account", profileHeading, `Admin · ${device}`, "Sign out"]);
    expect(app.texts()).not.toContain(name === "phone" ? "Profile on this computer" : "Profile on this device");
    expect(app.texts()).not.toContain(name === "phone" ? "Admin · this computer" : "Admin · this device");
  }, 60_000);

  test(`${name}: a practice account says its returns are never sent; a real account does not`, async () => {
    const app = await openSettings(size, { cloud: "practice", solo: true }, "account");
    await app.waitFor(ready);
    await app.waitFor("id:settings-account-practice");
    expectTexts(app, ["Practice account", "You can prepare returns; Buwiz never sends them to the BIR"]);
    const real = await openSettings(size, { cloud: "in", solo: true }, "account");
    await real.waitFor(ready);
    await real.waitUntil(() => calls(real).includes("cloud_account_refresh"), { timeout: 15000 });
    await real.waitFor("text:Buwiz account", { timeout: 15000 });
    expect(real.shows("id:settings-account-practice")).toBe(false);
  }, 90_000);

  test(`${name}: who is signed in, the registered name and email with a pencil each, Sign out and New tax profile`, async () => {
    const app = await openSettings(size, { solo: true }, "account");
    await app.waitFor(ready);
    expectTexts(app, ["Juana Santos", "juana@example.com", name === "phone" ? "Admin · this device" : "Admin · this computer", "Registered name", "TIN 000-123-453", "Email", "Printed on this profile's returns"]);
    // "Just me" with a taxpayer already: the owner always starts a new tax profile, so the add control stays.
    expect(app.shows("id:settings-add-account")).toBe(true);
    await app.press("id:settings-profile-email-edit");
    await app.waitFor("text:/view=profile/");
    expect(state(app)).toContain('view=profile {"edit":"address"}');
    const again = await openSettings(size, { solo: true }, "account");
    await again.press("id:settings-profile-name-edit");
    await again.waitFor("text:/view=profile/");
    expect(state(again)).toContain('view=profile {"edit":"taxpayer"}');
    // With no PIN there is nothing to sign back in with: Sign out says so and stays.
    const out = await openSettings(size, { solo: true }, "account");
    await out.press("id:settings-sign-out");
    await out.waitFor("text:With no device PIN there is nothing to sign back in with.");
    expect(state(out)).toContain("locked=false");
  }, 90_000);

  test(`${name}: a help desk's admin can add an account, and its codes are the Admin PIN and Admin authenticator`, async () => {
    const app = await openSettings(size, { helpdesk: "2468", signin: true }, "account");
    await app.waitFor(ready);
    await app.waitFor("text:Admin PIN");
    expectTexts(app, ["Help desk admin", "TIN 000-000-000", "Admin PIN", "Admin authenticator", "Signs in TIN 000-000-000; opens locked-out taxpayers"]);
    expect(app.shows("id:settings-add-account")).toBe(true);
    await app.press("id:settings-add-account");
    await app.waitFor("text:/view=new_taxpayer/");
  }, 60_000);

  // Gmail is desktop only: its sign-in waits on a local web address a phone cannot answer (taxpayer/Inbox.tsx). On a desktop
  // it also needs a build with a Google client id.
  if (name === "phone") {
    test("phone: Settings > Account has no Google card, so Gmail cannot be connected", async () => {
      const app = await openSettings(size, { google: true, solo: true }, "account");
      await app.waitFor(ready);
      expect(app.shows("id:settings-google")).toBe(false);
      expect(app.shows("id:settings-google-connect")).toBe(false);
      expect(app.texts()).not.toContain("Gmail");
    }, 60_000);
  } else {
    test(`${name}: Gmail connects, tracks receipts and disconnects; with no taxpayer it says to add one first`, async () => {
      const app = await openSettings(size, { google: true, solo: true }, "account");
      await app.waitFor("id:settings-google-connect");
      expectTexts(app, ["Google", "Gmail", "Receipt tracking", "Not connected. Reads BIR confirmation mail for Head office."]);
      expect(app.shows("id:settings-google-disconnect")).toBe(false);
      await app.press("id:settings-google-tracking-switch");
      await app.waitFor("text:Automated receipt tracking on.");
      expect(calls(app)).toContain("set_inbox_tracking true");
      await app.press("id:settings-google-connect");
      await app.waitFor("text:Connected as juana.inbox@example.com", { timeout: 15000 });
      expect(calls(app)).toContain("connect_inbox_oauth");
      expect(app.texts()).toContain("Reconnect");
      expect(app.shows("id:settings-google-disconnect")).toBe(true);
      await app.press("id:settings-google-disconnect");
      await app.waitFor("text:Not connected. Reads BIR confirmation mail for Head office.");
      expect(app.shows("id:settings-google-disconnect")).toBe(false);
      expect(calls(app)).toContain("disconnect_inbox_oauth");

      const none = await openSettings(size, { demo: false }, "account");
      await none.waitFor("id:settings-google-empty");
      expectTexts(none, ["No taxpayer yet", "Add a taxpayer before connecting a Gmail account."]);
    }, 90_000);

    test("desktop: a browser that does not open says so with Try again and Cancel, and both answers act", async () => {
      const app = await openSettings(size, { google: "browser-fail", solo: true }, "account");
      await app.waitFor("id:settings-google-connect");
      await app.press("id:settings-google-connect");
      await app.waitFor("text:The browser did not open for the Google sign-in");
      expect(app.shows("id:settings-google-message-try-again")).toBe(true);
      expect(app.shows("id:settings-google-message-cancel")).toBe(true);
      expect(app.texts().some((t) => t.includes("https://") || t.includes("state=") || t.includes("code_challenge="))).toBe(false);

      await app.press("id:settings-google-message-cancel");
      await app.waitFor("text:The browser did not open for the Google sign-in", { state: "gone" });
      expect(calls(app).filter((c) => c === "connect_inbox_oauth")).toHaveLength(1);

      await app.press("id:settings-google-connect");
      await app.waitFor("id:settings-google-message-try-again");
      await app.press("id:settings-google-message-try-again");
      await app.waitFor("text:The browser did not open for the Google sign-in");
      expect(calls(app).filter((c) => c === "connect_inbox_oauth")).toHaveLength(3);
    }, 90_000);

    test("desktop: a build with no Google client id offers no Connect, and says to use an app password", async () => {
      const app = await openSettings(size, { google: "unavailable", solo: true }, "account");
      await app.waitFor("id:settings-google");
      expectTexts(app, ["Gmail", "Google sign-in is not available in this version. Use an app password.", "Receipt tracking"]);
      expect(app.shows("id:settings-google-connect")).toBe(false);
      expect(app.texts()).not.toContain("OAuth failed: GOOGLE_CLIENT_ID must be set in .env");
    }, 60_000);

    test("desktop: a Gmail connection from an earlier build, in a build with no Google client id, says to disconnect and keeps Disconnect", async () => {
      const app = await openSettings(size, { google: "unavailable-connected", solo: true }, "account");
      await app.waitFor("id:settings-google");
      expectTexts(app, ["Gmail", "Google sign-in is not available in this version. Disconnect and use an app password."]);
      expect(app.texts()).not.toContain("Connected as juana.inbox@example.com");
      expect(app.shows("id:settings-google-connect")).toBe(false);
      expect(app.texts()).not.toContain("Reconnect");
      expect(app.texts().some((t) => t.includes("GOOGLE_CLIENT_ID"))).toBe(false);
      await app.press("id:settings-google-disconnect");
      await app.waitFor("text:Google sign-in is not available in this version. Use an app password.");
      expect(calls(app)).toContain("disconnect_inbox_oauth");
      expect(app.shows("id:settings-google-disconnect")).toBe(false);
    }, 60_000);
  }
}

for (const { name, size } of SIZES) {
  test(`${name}: an authenticator is added with the key and a code it shows, cancelled, refused when wrong, and removed`, async () => {
    const app = await openSettings(size, { solo: true, pin: "1234", signin: true }, "account");
    await app.waitFor(ready);
    expect(app.texts()).toContain("Use a 6-digit code from an authenticator app instead of the PIN");
    expect(app.shows("id:settings-totp-cells")).toBe(false);
    await app.press("id:settings-totp-btn");
    await app.waitFor("id:settings-totp-cells");
    const hint = () => app.texts().find((t) => t.startsWith("Add this key to your authenticator app, then type the code it shows: ")) ?? "";
    const secret = hint().split(": ")[1];
    expect(secret).toMatch(/^[A-Z2-7]{16,}$/);
    // Cancel forgets the key.
    await app.press("id:settings-totp-cancel");
    await app.waitFor("id:settings-totp-btn");
    expect(app.shows("id:settings-totp-cells")).toBe(false);

    await app.press("id:settings-totp-btn");
    await app.waitFor("id:settings-totp-cells");
    const second = hint().split(": ")[1];
    expect(second).not.toBe(secret);
    // A wrong code is refused and the key stays on screen.
    await app.type("id:settings-totp-cells", "000000");
    await app.press("id:settings-totp-confirm");
    await app.waitFor("id:settings-totp-cells");
    expect(app.texts()).not.toContain("Authenticator added.");
    expect(app.shows("id:settings-totp-btn")).toBe(false);
    await app.clear("id:settings-totp-cells");
    await app.type("id:settings-totp-cells", totpCode(second));
    await app.press("id:settings-totp-confirm");
    await app.waitFor("text:Authenticator added.");
    expect(app.texts()).toContain("A code from your authenticator app also signs you in");
    await app.press("id:settings-totp-btn");
    await app.waitFor("text:Authenticator removed.");
    expect(app.texts()).toContain("Add");
  }, 90_000);

  test(`${name}: the owner makes a new recovery key, and the old one is replaced`, async () => {
    const app = await openSettings(size, { solo: true, pin: "1234", signin: true, macLogin: name === "desktop" }, "account");
    await app.waitFor(ready);
    expect(app.texts()).toContain(name === "phone" ? "None yet. Make one: it signs you in if you forget the PIN" : "None yet. Without one, only your Mac login can reset a forgotten PIN");
    await app.press("id:settings-recovery-btn");
    await app.waitFor("id:settings-recovery-key");
    expect(app.texts()).toContain("Write it down now. It is shown once and works once.");
    const first = app.texts().find((t) => /^[A-Z0-9]{4}(-[A-Z0-9]{4}){3}$/.test(t));
    expect(first).toBeTruthy();
    // Leaving Settings forgets the key; back in, it is a button for a new one.
    await app.press(name === "phone" ? "id:tab-home" : "id:nav-home");
    await app.waitFor("id:home-dashboard");
    if (name === "phone") {
      // Home is a tab: Settings is reached again from the badge's menu, and opens on its list.
      await app.press("id:nb-avatar");
      await app.press("id:nb-menu-settings");
      // The menu closes as the page moves: until it is gone it still covers the list (a press on a row reaches the sheet in it).
      await app.waitFor("id:nb-menu-settings", { state: "gone" });
      await app.waitFor("id:settings-nav-account");
      await app.press("id:settings-nav-account");
    } else {
      await app.press("id:tb-back");
    }
    await app.waitFor("id:settings-recovery-btn");
    expect(app.shows("id:settings-recovery-key")).toBe(false);
    expect(app.texts()).toContain("Make a new key");
    expect(app.texts()).toContain("Signs you in if you forget the PIN. Making a new one cancels the old one");
  }, 90_000);

  test(`${name}: a taxpayer who signed in edits their own PIN and authenticator, and has no recovery key`, async () => {
    const app = await openSettings(size, { solo: true, signin: "taxpayer" }, "account");
    await app.waitFor(ready);
    expectTexts(app, ["My PIN", "My authenticator", name === "phone" ? "Not set. Anyone using this device can open this account" : "Not set. Anyone using this computer can open this account"]);
    expect(app.shows("id:settings-recovery")).toBe(false);
    await app.type("id:settings-pin-cells", "4321");
    await app.press("id:settings-pin-save");
    await app.waitFor("text:PIN saved. Sign-in asks for it from now on.");
    expect(app.texts()).toContain("Asked when you sign in with your TIN");
    expect(app.shows("id:settings-pin-clear")).toBe(true);
    expect(app.shows("id:settings-recovery-key")).toBe(false);
  }, 60_000);
}

for (const [os, macLogin, hint] of [
  ["windows", true, "None yet. Without one, only this computer's login can reset a forgotten PIN"],
  ["linux", false, "None yet. Make one: it signs you in if you forget the PIN"],
] as const) {
  test(`${os}: the recovery key's hint names only the ways in that are there`, async () => {
    const app = await openSettings({ ...WIDE, platform: os } as unknown as typeof WIDE, { solo: true, pin: "1234", signin: true, macLogin }, "account");
    await app.waitFor("id:settings-security");
    expect(app.texts()).toContain(hint);
  }, 60_000);
}
