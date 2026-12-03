// The client-handoff switch in Settings > Account > Security: the issue's own words, its default, and the owner-PIN gate.
import { expect, test } from "nsh/test";
import { goSection, openSettings } from "./testing";

test("phone: the switch is off by default; turning it on asks for the owner's PIN first", async () => {
  const app = await openSettings({}, { solo: true, pin: "1234", signin: "taxpayer" }, "account");
  await app.waitFor("id:settings-security");
  expect(app.texts()).toContain("I hand this device to clients");
  expect(app.shows("id:settings-pin")).toBe(true);
  expect(app.texts()).toContain("My PIN");
  expect(app.texts()).not.toContain("Client PIN");

  await app.press("id:settings-client-handoff-switch");
  await app.waitFor("id:settings-client-handoff-owner");
  expect(app.texts()).toContain("Turning this on needs the owner's PIN");
  await app.press("id:settings-client-handoff-cancel");
  await app.waitFor("id:settings-client-handoff-owner", { state: "gone" });
  expect(app.texts()).not.toContain("Client PIN");
}, 60_000);

test("desktop: a help-desk install comes up with the switch on, and turning it off asks for the owner's PIN first", async () => {
  const app = await openSettings({ width: 1440, height: 900, platform: "macos" }, { helpdesk: "2468", signin: "taxpayer" });
  await goSection(app, "account", "id:settings-security");
  expect(app.texts()).toContain("I hand this device to clients");

  await app.press("id:settings-client-handoff-switch");
  await app.waitFor("id:settings-client-handoff-owner");
  expect(app.texts()).toContain("Turning this off needs the owner's PIN");
  expect(app.texts()).toContain("Owner PIN");
  expect(app.texts()).toContain("Client PIN");
  await app.press("id:settings-client-handoff-cancel");
  await app.waitFor("id:settings-client-handoff-owner", { state: "gone" });
}, 60_000);
