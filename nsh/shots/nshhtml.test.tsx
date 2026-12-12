// Real-window proof of the native sheet (the HTML->NSH spike): Print preview's sheets are canvases drawn by
// SheetCanvas.tsx from Print.sheetDoc, not a web view. Opens the 2551Q preview of the demo taxpayer, shoots it at
// Fit width and 100%, scrolls the sheet and settles on it so a screen recording catches the whole sheet.
// `just nsh-shots nshhtml` saves ~/BuwizNsh/evidence/nshhtml/*.png. Headless there is no window to read: it ends
// once the preview request is up, as the other shots do.
import { open, expect, test } from "nsh/test";
import { LOOKS, shoot } from "./shoot";

for (const look of LOOKS.filter((l) => l.width >= 1000)) {
  test(`native sheet preview, ${look.name}`, async () => {
    const app = await open("../PrintDemo.tsx", {
      width: look.width,
      height: look.height,
      platform: look.platform,
      colorScheme: look.colorScheme,
      host: { params: { start: "form=2551Q/2026/3" } },
    });
    await app.waitFor("text:BIR Form 2551Q");
    await app.waitUntil(() => app.enabled("id:fp-print") && !app.shows("text:Opening…"));
    await app.wait(600);
    if (!(await shoot(app, `nshhtml-${look.name}-form`))) return;

    await app.press("id:fp-print");
    await app.waitFor("text:preview 2551Q: revision 1", { timeout: 30_000 });
    const key = app.texts().find((t) => t.startsWith("key: "))?.slice(5) ?? "2551Q";
    const preview = app.window(`print:${key}`);
    expect(preview.state()).not.toBeNull();
    // The canvas path: the sheet's canvases are mounted (a web view would carry no such ids).
    await app.waitFor("id:print-sheet-1", { timeout: 15_000 });
    await app.waitFor("id:print-sheet-2", { timeout: 15_000 });
    await app.wait(1500);
    await preview.screenshot(`nshhtml-${look.name}-preview.png`).catch((error) => console.log("preview screenshot:", String(error)));

    // 100%: the sheet at its own size, then back to Fit width.
    await app.press("id:print-zoom-100");
    await app.wait(1200);
    await preview.screenshot(`nshhtml-${look.name}-100.png`).catch((error) => console.log("preview screenshot:", String(error)));
    await app.press("id:print-zoom-fit");
    await app.wait(800);

    // Scroll the sheet slowly top to bottom, then settle back at the top: a recording sees the whole form.
    for (let i = 0; i < 6; i++) {
      await app.scroll("id:print-sheet", 700);
      await app.wait(500);
      if (i === 1) {
        await preview.screenshot(`nshhtml-${look.name}-page2.png`).catch((error) => console.log("preview screenshot:", String(error)));
      }
    }
    for (let i = 0; i < 6; i++) {
      await app.scroll("id:print-sheet", -700);
      await app.wait(400);
    }
    await app.wait(1200);
    await preview.screenshot(`nshhtml-${look.name}-top.png`).catch((error) => console.log("preview screenshot:", String(error)));
  }, 120_000);
}
