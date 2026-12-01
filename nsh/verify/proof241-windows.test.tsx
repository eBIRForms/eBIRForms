// Manual real-window proof for issue #241: a real profile export confirmation on Windows.
// It lives in verify/ so the cross-platform headless suite never picks it up.
// The system's save panel is answered outside this test; the export itself is the app's real host write.
import { open, test } from "nsh/test";
import { shoot } from "../shots/shoot";

test("Windows real export offers Open folder", async () => {
  const app = await open("../TaxpayerDemo.tsx", {
    width: 1280,
    height: 800,
    platform: "windows",
    colorScheme: "light",
    host: { params: { card: "export" } },
  });
  await app.waitFor("id:tp-export-btn");
  await app.press("id:tp-export-btn");
  await app.waitFor("text:/Saved BIR_Profile_.*\\.zip\\./", { timeout: 60_000 });
  await app.waitFor("id:toast-action");
  await shoot(app, "export-confirmation-windows");
}, 120_000);
