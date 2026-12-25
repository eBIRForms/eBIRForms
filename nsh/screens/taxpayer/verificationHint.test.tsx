// The verification paper tile's add verb follows the platform's main input: pointer on desktop, touch on mobile.
import { expect, open, test } from "nsh/test";

const ENTRY = "../../TaxpayerDemo.tsx";

test("desktop: an empty verification paper tile says Click to add", async () => {
  const app = await open(ENTRY, {
    width: 1440,
    height: 900,
    platform: "windows",
    host: { params: { start: "view=new_taxpayer" } },
  });
  await app.waitFor("id:new-tp-card");
  await app.waitFor("id:verify-tile-tin_id-add-hint");
  expect(app.texts()).toContain("Click to add");
  expect(app.texts()).not.toContain("Tap to add");
});

test("touch: an empty verification paper tile says Tap to add", async () => {
  const app = await open(ENTRY, {
    width: 390,
    height: 844,
    platform: "ios",
    host: { params: { start: "view=new_taxpayer" } },
  });
  await app.waitFor("id:new-tp-card");
  await app.waitFor("id:verify-tile-tin_id-add-hint");
  expect(app.texts()).toContain("Tap to add");
  expect(app.texts()).not.toContain("Click to add");
});
