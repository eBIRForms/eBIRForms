// Real-window proof for issue #241: the profile export confirmation on Windows.
import { open, test } from "nsh/test";
import { shoot } from "./shoot";

test("Windows export confirmation proof", async () => {
  const app = await open("../TaxpayerDemo.tsx", {
    width: 1280,
    height: 800,
    platform: "windows",
    colorScheme: "light",
    host: { params: { card: "export", exportPath: "C:\\BuwizProof\\BIR_Profile.zip" } },
  });
  await app.waitFor("id:tp-export-btn");
  await app.press("id:tp-export-btn");
  await app.wait(2_000);
  await shoot(app, "export-confirmation-windows");
}, 120_000);
