// Account-synced profiles whose server row carried no taxpayer type: forms and Activate stay closed until the person chooses the type in the profile edit.
import { expect, open, test } from "nsh/test";

const ENTRY = "../../TaxpayerDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const };
const openDesktop = (params: Record<string, unknown>) => open(ENTRY, { ...WIDE, host: { params } });
const openPhone = (params: Record<string, unknown>) => open(ENTRY, { host: { params } });

test("phone: forms are replaced by the missing-type ask while the type is unconfirmed", async () => {
  const app = await openPhone({ typeUnconfirmed: true, start: "view=forms" });
  await app.waitFor("id:tp-type-needed");
  expect(app.texts()).toContain("The Buwiz account did not say this profile's taxpayer type. Choose it before opening forms or activating the TIN.");
  expect(app.shows("id:tp-new-return")).toBe(false);
  expect(app.shows("id:tp-form-1601C")).toBe(false);
}, 30_000);

test("phone: templates are replaced by the missing-type ask while the type is unconfirmed", async () => {
  const app = await openPhone({ typeUnconfirmed: true, start: "view=templates" });
  await app.waitFor("id:tp-type-needed");
  expect(app.shows("id:tp-templates-tab")).toBe(false);
}, 30_000);

test("desktop: choosing the type opens forms and Activate; saving without a choice refuses", async () => {
  const app = await openDesktop({ typeUnconfirmed: true, tins: "not_activated", start: "view=profile" });
  await app.waitFor("id:tp-header-tin-status-state");
  expect(app.texts()).toContain("Choose taxpayer type");
  expect(app.shows("id:tp-verification-activate")).toBe(false);

  await app.press("id:tp-sec-taxpayer-edit");
  await app.waitFor("id:tp-type-trigger");
  await app.press("id:tp-taxpayer-save");
  await app.waitFor("text:Choose the taxpayer type.");
  await app.press("id:tp-type-trigger");
  await app.press("text:Corporation");
  await app.press("id:tp-taxpayer-save");
  await app.waitFor("id:tp-verification-activate", { timeout: 10000 });

  await app.press("id:tp-tabs-forms");
  await app.waitFor("id:tp-form-1601C", { timeout: 10000 });
  expect(app.shows("id:tp-type-needed")).toBe(false);
  expect(app.shows("id:tp-new-return")).toBe(true);
}, 40_000);

test("desktop: the frame's New return button opens the missing-type edit instead of the return dialog", async () => {
  const app = await openDesktop({ typeUnconfirmed: true, start: "view=forms" });
  await app.waitFor("id:tp-type-needed");
  await app.press("id:tb-sidebar");
  await app.waitFor("id:tb-new");
  await app.press("id:tb-new");
  await app.waitFor("id:tp-type-trigger", { timeout: 10000 });
  expect(app.shows("id:new-return")).toBe(false);
  expect(app.texts()).toContain("Choose the taxpayer type before opening forms.");
}, 30_000);
