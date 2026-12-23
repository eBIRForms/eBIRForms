// The selected tax profile's Client PIN row: visibility, cancel, a wrong owner PIN, set/change/remove, phone and desktop.
import { type App, expect, open, test } from "nsh/test";
import { calls, openSettings, state, WIDE } from "./testing";

const ENTRY = "../../SettingsDemo.tsx";
const CLIENT = "Sample Trading Corp";

async function openProfile(size: Record<string, unknown>, clientpin: "on" | "off", extra: Record<string, unknown> = {}): Promise<App> {
  const app = await open(ENTRY, {
    ...size,
    host: { params: { readout: true, noise: true, start: "view=profile", solo: true, second: "nopin", signin: true, clientpin, ...extra } },
  });
  await app.waitFor("id:tp-page-profile", { timeout: 30000 });
  return app;
}

async function pickClient(app: App, name = CLIENT): Promise<void> {
  await app.press(app.shows("id:nb-search") ? "id:nb-search" : "id:sb-search");
  await app.waitFor("id:palette-input");
  await app.type("id:palette-input", name.toLowerCase());
  await app.press("id:palette-item-0");
  await app.waitFor("id:tp-page-profile");
  await app.waitFor("id:palette-input", { state: "gone" });
}

for (const [name, size] of [["phone", {}], ["desktop", WIDE]] as const) {
  test(`${name}: the row follows hand-off and never appears for the solo owner's own profile`, async () => {
    const off = await openProfile(size, "off");
    await pickClient(off);
    expect(off.shows("id:settings-client-pin")).toBe(false);

    const on = await openProfile(size, "on");
    expect(on.shows("id:settings-client-pin")).toBe(false);
    await pickClient(on);
    await on.waitFor("id:settings-client-pin");
    expect(on.texts()).toContain("Sample Trading Corp cannot use Client sign-in yet.");
    expect(on.shows("id:settings-pin")).toBe(false);
  }, 60_000);

  test(`${name}: half-typed client PIN digits go with the tax profile and with the page`, async () => {
    const app = await openProfile(size, "on");
    await pickClient(app);
    await app.waitFor("id:settings-client-pin");
    await app.type("id:settings-client-pin-cells", "24");
    await pickClient(app, "Juana Santos");
    await app.waitFor("id:settings-client-pin", { state: "gone" });
    await pickClient(app);
    await app.waitFor("id:settings-client-pin");
    expect(app.value("id:settings-client-pin-cells")).toBe("");

    await app.type("id:settings-client-pin-cells", "2468");
    await app.press("id:settings-client-pin-save");
    await app.waitFor("id:settings-client-pin-owner");
    await app.press(name === "phone" ? "id:tab-home" : "id:nav-home");
    await app.waitFor("id:home");
    await pickClient(app);
    await app.waitFor("id:settings-client-pin");
    expect(app.value("id:settings-client-pin-cells")).toBe("");
    expect(app.shows("id:settings-client-pin-owner")).toBe(false);
  }, 60_000);

  test(`${name}: cancel writes nothing, a wrong owner PIN writes nothing, then set and remove tell the truth`, async () => {
    const app = await openProfile(size, "on");
    await pickClient(app);
    await app.waitFor("id:settings-client-pin");
    await app.type("id:settings-client-pin-cells", "2468");
    await app.press("id:settings-client-pin-save");
    await app.waitFor("id:settings-client-pin-owner");
    await app.press("id:settings-client-pin-cancel");
    await app.waitFor("id:settings-client-pin-owner", { state: "gone" });
    expect(app.texts().some((t) => t.startsWith("calls: set_client_pin"))).toBe(false);

    await app.type("id:settings-client-pin-cells", "2468");
    await app.press("id:settings-client-pin-save");
    await app.waitFor("id:settings-client-pin-owner-cells");
    await app.type("id:settings-client-pin-owner-cells", "9999");
    await app.waitFor("text:Wrong PIN.");
    expect(app.texts()).toContain("Sample Trading Corp cannot use Client sign-in yet.");
    expect(app.texts().some((t) => t.includes("set_client_pin 000111225 write owner-miss"))).toBe(true);
    await app.waitFor("id:settings-client-pin-owner", { state: "gone" });
    const writesAfterMiss = calls(app).filter((c) => c.startsWith("set_client_pin ")).length;
    await app.press("id:settings-client-pin-save");
    await app.waitFor("text:Type all 4 digits of the client PIN first.");
    expect(app.shows("id:settings-client-pin-owner")).toBe(false);
    expect(calls(app).filter((c) => c.startsWith("set_client_pin ")).length).toBe(writesAfterMiss);

    await app.type("id:settings-client-pin-cells", "2468");
    await app.press("id:settings-client-pin-save");
    await app.waitFor("id:settings-client-pin-owner-cells");
    await app.type("id:settings-client-pin-owner-cells", "0817");
    await app.waitFor("text:Client PIN saved.");
    expect(app.texts()).toContain("Asked when Sample Trading Corp uses Client sign-in.");
    expect(app.value("id:settings-client-pin-cells")).toBe("");
    expect(app.texts()).toContain("Change");

    await app.type("id:settings-client-pin-cells", "1357");
    await app.press("id:settings-client-pin-save");
    await app.waitFor("id:settings-client-pin-owner-cells");
    await app.type("id:settings-client-pin-owner-cells", "0817");
    await app.waitFor("text:Client PIN saved.");
    expect(calls(app)).toContain("set_client_pin 000111225 write-change owner-ok");

    await app.press("id:settings-client-pin-remove");
    await app.waitFor("id:settings-client-pin-owner-cells");
    await app.type("id:settings-client-pin-owner-cells", "0817");
    await app.waitFor("text:Client PIN removed.");
    expect(app.texts()).toContain("Sample Trading Corp cannot use Client sign-in yet.");
  }, 90_000);
}

for (const [name, size] of [["phone", {}], ["desktop", WIDE]] as const) {
  test(`${name}: a client session keeps its own PIN row and never gets the owner-mediated row`, async () => {
    const app = await openProfile(size, "on", { signin: "taxpayer" });
    await app.waitFor("id:tp-page-profile");
    expect(app.shows("id:settings-client-pin")).toBe(false);

    const settings = await openSettings(size, { solo: true, pin: "1234", signin: "taxpayer", clientpin: "on" }, "account");
    await settings.waitFor("id:settings-security");
    expect(settings.shows("id:settings-client-pin")).toBe(false);
    expect(settings.shows("id:settings-pin")).toBe(true);
    expect(settings.texts()).toContain("Client PIN");
    expect(settings.texts()).toContain("Asked when you sign in with your TIN");
  }, 60_000);

  test(`${name}: a help-desk install shows the row for a client profile`, async () => {
    const app = await openProfile(size, "on", { helpdesk: "2468" });
    await pickClient(app);
    await app.waitFor("id:settings-client-pin");
    expect(app.texts()).toContain("Sample Trading Corp cannot use Client sign-in yet.");
  }, 60_000);
}

test("desktop: in an owner-lock session Log out and Settings Sign out lock the app", async () => {
  const menu = await openProfile(WIDE, "on");
  await menu.waitFor("id:account-row");
  await menu.press("id:account-row");
  await menu.waitFor("id:menu-logout");
  await menu.press("id:menu-logout");
  await menu.waitFor("id:owner-lock-page");

  const settings = await openSettings(WIDE, { solo: true, signin: true, clientpin: "on" }, "account");
  await settings.waitFor("id:settings-security");
  await settings.press("id:settings-sign-out");
  await settings.waitFor("id:owner-lock-page");
}, 60_000);

test("desktop: in a client session Log out signs out and keeps the way back to the owner PIN", async () => {
  const app = await openSettings(WIDE, { solo: true, second: "nopin", pin: "1234", signin: "taxpayer", clientpin: "on" }, "account");
  await app.waitFor("id:settings-security");
  await app.press("id:account-row");
  await app.waitFor("id:menu-logout");
  await app.press("id:menu-logout");
  await app.waitFor("text:Signed out.");
  expect(calls(app)).toContain("lock_now");
  expect(state(app)).toContain("ownerGate=locked");
  expect(app.shows("id:home")).toBe(false);
  await app.waitFor("id:auth-owner-pin-return");
  await app.press("id:auth-owner-pin-return");
  await app.waitFor("id:owner-lock-page");
  await app.type("id:owner-lock-pin", "0817");
  await app.waitFor("id:home", { timeout: 15000 });
  expect(app.shows("id:sign-in")).toBe(false);
  expect(app.shows("id:home-tp-000123453")).toBe(true);
  expect(app.shows("id:home-tp-000111225")).toBe(true);
}, 60_000);

test("desktop: after a client Log out, Lock and the owner PIN end on the owner's Home", async () => {
  const app = await openSettings(WIDE, { solo: true, second: "nopin", pin: "1234", signin: "taxpayer", clientpin: "on" }, "account");
  await app.waitFor("id:settings-security");
  await app.press("id:account-row");
  await app.waitFor("id:menu-logout");
  await app.press("id:menu-logout");
  await app.waitFor("text:Signed out.");
  await app.keyboard.press("mod+l");
  await app.waitFor("id:owner-lock-page");
  await app.type("id:owner-lock-pin", "0817");
  await app.waitFor("id:home", { timeout: 15000 });
  expect(app.shows("id:sign-in")).toBe(false);
  expect(app.shows("id:home-tp-000123453")).toBe(true);
  expect(app.shows("id:home-tp-000111225")).toBe(true);
}, 60_000);

test("desktop: without an owner PIN lock the signed-out page has no owner-PIN return", async () => {
  const app = await openSettings(WIDE, { solo: true, pin: "1234", signin: "taxpayer" }, "account");
  await app.waitFor("id:settings-security");
  await app.press("id:account-row");
  await app.waitFor("id:menu-logout");
  await app.press("id:menu-logout");
  await app.waitFor("text:Signed out.");
  expect(app.shows("id:auth-owner-pin-return")).toBe(false);
}, 60_000);
