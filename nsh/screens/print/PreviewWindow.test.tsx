// The preview window's toolbar (PreviewWindow) over a made-up preview, with buttons that only record their calls
// (PreviewDemo.tsx): the summary, Print and Save as PDF, busy and failure notes, the zoom choice, and what shows the
// sheet (the canvases, the pictures or the web view: one of them, decided once). At a desktop window's
// size and at the least width the window allows (560); a phone has no preview window (print.test.tsx).
import { expect, open, test } from "nsh/test";

const DEMO = "./PreviewDemo.tsx";

test("desktop: the info popover says the page rule; Print and Save as PDF ask for their work and note the result", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-window");
  // The page rule is not in the toolbar: the info button's popover says it.
  expect(app.texts()).not.toContain("A4 · 4 pages · Folio sheet at 88%");
  expect(app.shows("id:print-zoom-out")).toBe(true);
  expect(app.shows("id:print-zoom-in")).toBe(true);
  expect(app.shows("id:print-zoom-100")).toBe(true);
  expect(app.shows("id:print-zoom-fit")).toBe(true);
  await app.press("id:print-info");
  await app.waitFor("text:A4 · 4 pages · Folio sheet at 88%");

  await app.press("id:print-print");
  // Busy: neither button works twice, and the busy one is a spinner (no toolbar text).
  expect(app.enabled("id:print-print")).toBe(false);
  expect(app.enabled("id:print-save-pdf")).toBe(false);
  // The call is recorded as it starts; the button works again once the work ends.
  await app.waitUntil(() => app.enabled("id:print-print"));
  expect(app.texts()).toContain("calls: print 2551Q");

  await app.press("id:print-save-pdf");
  await app.waitFor("text:Saved BIR Form 2551Q.pdf");
  expect(app.texts()).toContain("calls: print 2551Q, save 2551Q");
  expect(app.enabled("id:print-print")).toBe(true);
});

test("desktop: a cancelled save says nothing; a failure says why, in words", async () => {
  const cancelled = await open(DEMO, { width: 940, height: 900, platform: "macos", host: { params: { mode: "cancel" } } });
  await cancelled.press("id:print-save-pdf");
  await cancelled.waitFor("text:calls: save 2551Q");
  expect(cancelled.texts().some((t) => t.startsWith("Saved"))).toBe(false);

  const failing = await open(DEMO, { width: 940, height: 900, platform: "macos", host: { params: { mode: "fail" } } });
  await failing.press("id:print-print");
  await failing.waitFor("text:No printer is available.");
  expect(failing.enabled("id:print-print")).toBe(true);
  await failing.press("id:print-save-pdf");
  await failing.waitFor("text:Could not save the PDF: the disk is full.");
});

test("desktop: a wait that never ends has a Cancel that always works and is logged", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos", host: { params: { mode: "hang" } } });
  await app.waitFor("id:print-window");
  expect(app.shows("id:print-stop-waiting")).toBe(false);
  await app.press("id:print-save-pdf");
  await app.waitFor("id:print-stop-waiting");
  expect(app.enabled("id:print-save-pdf")).toBe(false);
  await app.press("id:print-stop-waiting");
  await app.waitFor("text:Stopped waiting. Press the button again to try once more.");
  expect(app.shows("id:print-stop-waiting")).toBe(false);
  expect(app.enabled("id:print-save-pdf")).toBe(true);
  expect(app.enabled("id:print-print")).toBe(true);
  expect(app.texts()).toContain("calls: save 2551Q, stopped Save as PDF");
  // The buttons work again after it.
  await app.press("id:print-print");
  await app.waitFor("text:calls: save 2551Q, stopped Save as PDF, print 2551Q");
});

test("the least width of the window (560): both buttons are there and press", async () => {
  const app = await open(DEMO, { width: 560, height: 700, platform: "macos" });
  await app.waitFor("id:print-window");
  expect(app.shows("id:print-print")).toBe(true);
  expect(app.shows("id:print-save-pdf")).toBe(true);
  await app.press("id:print-print");
  await app.waitFor("text:calls: print 2551Q");
});

test("the zoom buttons step by 5%, and 100% and Fit width reset", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-window");
  // Fit width at first: the step starts from the fitted percent.
  await app.press("id:print-zoom-in");
  await app.press("id:print-zoom-in");
  await app.press("id:print-zoom-out");
  await app.press("id:print-zoom-100");
  await app.press("id:print-info");
  await app.waitFor("text:Showing at 100%");
  await app.press("id:print-zoom-fit");
  expect(app.shows("id:print-sheet")).toBe(true);
});

test("Fit width says the percent that shows, and the steps start from it: the web view's page fits its own sheets", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos", host: { params: { mode: "other-web" } } });
  await app.waitFor("id:print-sheet");
  /** Opens the info popover, reads the line, and closes it again with its trigger. */
  const showing = async (line: string) => {
    await app.press("id:print-info");
    await app.waitFor(`text:${line}`);
    await app.press("id:print-info");
    await app.waitUntil(() => !app.shows("id:print-info-zoom"));
  };
  // The page fits an A4 sheet (793.7 wide) into its own width less 48: 892 / 793.7, not the 100% the toolbar took it for.
  await showing("Showing at 112%");
  // So a step moves 5% from what shows: up to the next 5 over, down to the next 5 under.
  await app.press("id:print-zoom-in");
  await showing("Showing at 115%");
  await app.press("id:print-zoom-fit");
  await app.press("id:print-zoom-out");
  await showing("Showing at 110%");
  await app.press("id:print-zoom-fit");
  await showing("Showing at 112%");

  // The canvases fit their sheets with a 16 point desk each side: 908 / 793.7.
  const canvases = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await canvases.waitFor("id:print-sheet-1");
  await canvases.press("id:print-info");
  await canvases.waitFor("text:Showing at 114%");
});

test("the canvas path mounts the sheet's canvases; without sheetDoc the web view shows", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-sheet-1");
  const web = await open(DEMO, { width: 940, height: 900, platform: "macos", host: { params: { mode: "webview" } } });
  await web.waitFor("id:print-window");
  await web.waitFor("id:print-sheet");
});

test("a form the canvases draw is asked as a document only, and its page load is counted once", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-sheet-1");
  expect(app.shows("id:print-form-guide")).toBe(true);
  expect(app.texts()).toContain("asked: doc");
  expect(app.texts()).toContain("page loads: 1");
  // A newer document is parsed for the canvases again, and is no new page load.
  await app.press("id:pd-revise");
  await app.waitFor("text:asked: doc, doc");
  expect(app.texts()).toContain("page loads: 1");
});

test("Windows and Linux, where the pictures exist too: the canvases' form asks for no picture and counts one page load", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "windows", host: { params: { mode: "pictures" } } });
  await app.waitFor("id:print-sheet-1");
  expect(app.shows("id:print-form-guide")).toBe(true);
  expect(app.texts()).toContain("asked: doc");
  expect(app.texts()).toContain("page loads: 1");
  await app.press("id:pd-revise");
  await app.waitFor("text:asked: doc, doc");
  expect(app.texts()).toContain("page loads: 1");
});

test("a form the canvases do not draw keeps the pictures: its document is asked once, the pictures at every revision", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "windows", host: { params: { mode: "other" } } });
  await app.waitFor("id:print-sheet-1");
  // The pictures show it, as before the canvases: no Form guide, one page load.
  expect(app.shows("id:print-form-guide")).toBe(false);
  expect(app.texts()).toContain("asked: doc, sheets");
  expect(app.texts()).toContain("page loads: 1");
  await app.press("id:pd-revise");
  await app.waitFor("text:asked: doc, sheets, sheets");
  expect(app.texts()).toContain("page loads: 1");
});

test("a form the canvases do not draw keeps the web view's page where there are no pictures; its document is asked once", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos", host: { params: { mode: "other-web" } } });
  await app.waitFor("id:print-sheet");
  expect(app.shows("id:print-sheet-1")).toBe(false);
  expect(app.shows("id:print-form-guide")).toBe(false);
  await app.press("id:pd-revise");
  await app.waitFor("text:revision: 2");
  expect(app.texts()).toContain("asked: doc");
});

test("a document for the canvases that fails leaves the sheet to the web view, with no failure note", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos", host: { params: { mode: "no-doc" } } });
  await app.waitFor("id:print-sheet");
  expect(app.shows("id:print-sheet-1")).toBe(false);
  expect(app.shows("id:print-form-guide")).toBe(false);
  expect(app.texts()).toContain("asked: doc");
  expect(app.texts().some((t) => t.startsWith("The sheet did not load"))).toBe(false);
});

test("a document the canvases cannot draw whole hands the preview to the web view, from the document as it is then", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos", host: { params: { mode: "words" } } });
  await app.waitFor("id:print-sheet-1");
  expect(app.shows("id:print-form-guide")).toBe(true);
  expect(app.texts()).toContain("asked: doc");
  // The newer document comes with no sheets (it holds words that are no caption and no field): the canvases and
  // their Form guide go, and the web view shows the page, read from the Rust side as it is now.
  await app.press("id:pd-revise");
  await app.waitFor("text:asked: doc, doc, page");
  await app.waitUntil(() => !app.shows("id:print-sheet-1"));
  expect(app.shows("id:print-sheet")).toBe(true);
  expect(app.shows("id:print-form-guide")).toBe(false);
  // From here on the page follows by its scripts, as for any form the canvases do not draw: no more questions.
  await app.press("id:pd-revise");
  await app.waitFor("text:revision: 3");
  expect(app.texts()).toContain("asked: doc, doc, page");
});

test("Windows and Linux: a document the canvases cannot draw whole hands the preview to the pictures", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "windows", host: { params: { mode: "words-pictures" } } });
  await app.waitFor("id:print-sheet-1");
  expect(app.shows("id:print-form-guide")).toBe(true);
  await app.press("id:pd-revise");
  await app.waitFor("text:asked: doc, doc, sheets");
  await app.waitUntil(() => !app.shows("id:print-form-guide"));
  await app.waitFor("id:print-sheet-1");
  // The pictures follow every revision from here on, and the document is asked no more.
  await app.press("id:pd-revise");
  await app.waitFor("text:asked: doc, doc, sheets, sheets");
});

test("desktop: the Form guide switch is there, off by default, and presses on", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-window");
  expect(app.shows("id:print-form-guide")).toBe(true);
  await app.press("id:print-form-guide");
  await app.press("id:print-form-guide");
});

test("phone: no Form guide switch (the preview's click-to-focus is a desktop thing)", async () => {
  const app = await open(DEMO, { width: 390, height: 844, platform: "ios" });
  await app.waitFor("id:print-window");
  expect(app.shows("id:print-form-guide")).toBe(false);
});

test("desktop: with the form guide OFF a canvas press focuses nothing; toggled ON, a press on a mapped cell focuses it", async () => {
  // The demo fixture registers its own bridge inside the app's engine (a test file's module state never
  // crosses into it) and logs every focus with the button calls, as `focus 0:0` for the demo cell's row.
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-sheet-1");
  // OFF by default: pressing the sheet does nothing at all.
  await app.press("id:print-sheet-1");
  expect(app.texts().some((t) => t.includes("focus"))).toBe(false);
  // Toggled on: the same press lands on the demo cell and focuses its target.
  await app.press("id:print-form-guide");
  await app.press("id:print-sheet-1");
  await app.waitFor("text:/focus 0:0/");
});
