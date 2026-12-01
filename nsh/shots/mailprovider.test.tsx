// Real-window screenshots of the confirmation-inbox mail provider picker. `nsh test nsh/shots/mailprovider.test.tsx
// --target windows` saves the desktop proof; a Mac run can reuse the same flow for the phone-sized pictures.
import { expect, open, test } from "nsh/test";
import { shoot } from "./shoot";

const ENTRY = "../TaxpayerDemo.tsx";

test("mail provider picker, desktop", async () => {
  const app = await open(ENTRY, {
    width: 1440,
    height: 900,
    platform: "windows",
    colorScheme: "light",
    host: { params: { start: "view=profile", branch: true, setup: true } },
  });
  await app.waitFor("id:tp-page-profile", { timeout: 30_000 });
  await app.scroll("id:main-scroll", 700);
  await app.scroll("id:main-scroll", 900);
  await app.scroll("id:main-scroll", 500).catch(() => {});
  await app.wait(300);
  await app.press("id:tp-inbox-edit");
  await app.waitFor("id:tp-inbox-provider", { timeout: 15_000 });
  await app.wait(400);
  await shoot(app, "mail-provider-picker-after-gmail-windows-desktop");

  await app.press("id:tp-inbox-provider >> label:Yahoo Mail");
  await app.waitFor("text:imap.mail.yahoo.com · 993", { timeout: 10_000 });
  await app.wait(200);
  await shoot(app, "mail-provider-picker-after-yahoo-windows-desktop");

  await app.press("id:tp-inbox-provider >> label:Other");
  await app.waitFor("id:tp-inbox-host", { timeout: 10_000 });
  await app.wait(200);
  await shoot(app, "mail-provider-picker-after-other-windows-desktop");
  expect(app.shows("id:tp-inbox-provider")).toBe(true);
}, 120_000);
