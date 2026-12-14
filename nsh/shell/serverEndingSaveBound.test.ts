// Regression for #1057: the pre-close save may wedge in ready()/idle(). The shell's own bounded wait must still
// acknowledge the ending generation and read an already-posted ended generation, so the gate is not lost until restart.
import { open, test } from "nsh/test";
import { warmForms } from "../bir/testing";

warmForms();

test("a stuck pre-close save is bounded and never stops the ended notice from locking", async () => {
  const page = await open("../screens/form/FormPageAny.tsx", {
    width: 1440,
    height: 900,
    platform: "macos",
    host: { params: { formCode: "2551Q", year: 2025, period: 4, observeLeave: true, serverEndingSave: true, serverEndingSaveHang: true, serverNoticeMs: 100 } },
  });
  await page.waitFor("text:BIR Form 2551Q");

  await page.keyboard.press("cmd+shift+f12");
  await page.waitFor("text:savecalls 1", { timeout: 10_000 });
  await page.keyboard.press("cmd+shift+f12");
  await page.waitFor("text:saveack 1", { timeout: 15_000 });
  await page.waitFor("text:cloudlocked true", { timeout: 10_000 });
}, 60_000);
