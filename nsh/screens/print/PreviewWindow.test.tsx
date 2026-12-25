// The preview window's toolbar (PreviewWindow) over a made-up preview, with buttons that only record their calls
// (PreviewDemo.tsx): the summary, Print and Save as PDF, busy and failure notes, the zoom choice, and what shows the
// sheet (the canvases, the pictures or the web view: one of them, decided once). At a desktop window's
// size and at the least width the window allows (560); a phone has no preview window (print.test.tsx).
import { expect, open, test } from "nsh/test";

const DEMO = "./PreviewDemo.tsx";

test("desktop: the info popover says the page rule; Print and Save as PDF ask for their work and note the result", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-window");
  expect(app.shows("id:print-window-identity:main")).toBe(true);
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
  expect(app.texts()).toContain("calls: print 2551Q window main");

  await app.press("id:print-save-pdf");
  await app.waitFor("text:Saved BIR Form 2551Q.pdf");
  expect(app.texts()).toContain("calls: print 2551Q window main, save 2551Q");
  expect(app.enabled("id:print-print")).toBe(true);
});

test("desktop: a cancelled print says so plainly, not as a failure", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "linux", host: { params: { mode: "cancel-print" } } });
  await app.press("id:print-print");
  await app.waitFor("text:Print cancelled.");
  expect(app.texts()).not.toContain("No printer is available.");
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
  await app.waitFor("text:calls: save 2551Q, stopped Save as PDF, print 2551Q window main");
});

test("the least width of the window (560): both buttons are there and press", async () => {
  const app = await open(DEMO, { width: 560, height: 700, platform: "macos" });
  await app.waitFor("id:print-window");
  expect(app.shows("id:print-print")).toBe(true);
  expect(app.shows("id:print-save-pdf")).toBe(true);
  await app.press("id:print-print");
  await app.waitFor("text:calls: print 2551Q window main");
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

test("Fit width says the canvas percent that shows, and the steps start from it", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "linux" });
  await app.waitFor("id:print-sheet-1");
  /** Opens the info popover, reads the line, and closes it again with its trigger. */
  const showing = async (line: string) => {
    await app.press("id:print-info");
    await app.waitFor(`text:${line}`);
    await app.press("id:print-info");
    await app.waitUntil(() => !app.shows("id:print-info-zoom"));
  };
  // The canvas fits its A4 sheet (793.7 window points wide) into 940 less the 16 point desk each side: 908 / 793.7.
  await showing("Showing at 114%");
  await app.press("id:print-zoom-in");
  await showing("Showing at 115%");
  await app.press("id:print-zoom-fit");
  await app.press("id:print-zoom-out");
  await showing("Showing at 110%");
});

test("the canvas path mounts the sheet's canvases", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-sheet-1");
});

test("the page visibility markers follow the scroll viewport", async () => {
  const app = await open(DEMO, { width: 560, height: 900, platform: "macos" });
  await app.waitFor("id:print-sheet-1-visible");
  expect(app.shows("id:print-sheet-2-visible")).toBe(false);
  await app.scroll("id:print-sheet", 763);
  await app.waitFor("id:print-sheet-2-visible");
  expect(app.shows("id:print-sheet-1-visible")).toBe(false);
});

test("the PageOps canvas mounts the sheet, asks for the data at each revision, and counts one load", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "linux" });
  await app.waitFor("id:print-sheet-1");
  expect(app.shows("id:print-form-guide")).toBe(true);
  expect(app.texts()).toContain("asked: ops");
  expect(app.texts()).toContain("page loads: 1");
  // A newer document is read again from committed-sheet data, and is no new page load.
  await app.press("id:pd-revise");
  await app.waitFor("text:asked: ops, ops");
  await app.waitFor("id:print-doc-revision-2");
  expect(app.texts()).toContain("page loads: 1");
});

test("macOS draws the committed PageOps canvas, asking for the data at each revision", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-sheet-1");
  expect(app.texts()).toContain("asked: ops");
  expect(app.texts()).not.toContain("asked: doc");
  await app.press("id:pd-revise");
  await app.waitFor("text:asked: ops, ops");
  expect(app.texts()).toContain("page loads: 1");
});

test("Windows draws the committed PageOps canvas, asking for the data at each revision", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "windows" });
  await app.waitFor("id:print-sheet-1");
  expect(app.texts()).toContain("asked: ops");
  expect(app.texts()).not.toContain("asked: doc");
  await app.press("id:pd-revise");
  await app.waitFor("text:asked: ops, ops");
  expect(app.texts()).toContain("page loads: 1");
});

test("a PageOps failure says why; there is no web-view or raster fallback", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "linux", host: { params: { mode: "no-doc" } } });
  await app.waitFor("id:print-window");
  await app.waitFor("text:/The sheet did not load: The preview is closed/");
  expect(app.shows("id:print-sheet-1")).toBe(false);
  expect(app.texts()).toContain("asked: ops");
});

test("a failed revision clears the sheet it replaces instead of showing stale values", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "linux", host: { params: { mode: "fail-revision" } } });
  await app.waitFor("id:print-sheet-1");
  await app.press("id:pd-revise");
  await app.waitFor("text:/The sheet did not load: The preview is closed/");
  await app.waitUntil(() => !app.shows("id:print-sheet-1"));
  expect(app.texts()).toContain("asked: ops, ops");
});

test("desktop: the Form guide switch is there, off by default, and presses on", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "linux" });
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
  const app = await open(DEMO, { width: 940, height: 900, platform: "linux" });
  await app.waitFor("id:print-sheet-1");
  // OFF by default: pressing the sheet does nothing at all.
  await app.press("id:print-sheet-1");
  expect(app.texts().some((t) => t.includes("focus"))).toBe(false);
  // Toggled on: the same press lands on the demo cell and focuses its target.
  await app.press("id:print-form-guide");
  await app.press("id:print-sheet-1");
  await app.waitFor("text:/focus 0:0/");
});

test("desktop: a press on page 3 keeps the view on page 3; a focus on the form page brings the field's first box into view and outlines it", async () => {
  const app = await open(DEMO, { width: 560, height: 900, platform: "macos" });
  await app.waitFor("id:print-sheet-1-visible");
  await app.press("id:print-form-guide");
  await app.scroll("id:print-sheet", 1526);
  await app.waitFor("id:print-sheet-3-visible");
  // The press focuses the demo field, whose first printed box is on page 1: the view stays where the click was.
  await app.press("id:print-sheet-3");
  await app.waitFor("text:/focus 0:0/");
  await app.waitFor("id:print-hover-box");
  await app.wait(600);
  expect(app.shows("id:print-sheet-3-visible")).toBe(true);
  expect(app.shows("id:print-guide-p1c50")).toBe(false);
  // The filer focuses the field on the form page: the form takes the outline back and the view goes to its first box.
  await app.press("id:pd-focus-form");
  await app.waitFor("id:print-sheet-1-visible");
  await app.waitFor("id:print-guide-p1c50");
  expect(app.shows("id:print-hover-box")).toBe(false);
});

test("desktop: a closed preview lets go of its clicked box: opened again, the form's focused field is outlined", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "linux" });
  await app.waitFor("id:print-sheet-1");
  await app.press("id:print-form-guide");
  await app.press("id:print-sheet-1");
  await app.waitFor("id:print-hover-box");
  expect(app.shows("id:print-guide-p1c50")).toBe(false);
  await app.press("id:pd-close");
  await app.waitUntil(() => !app.shows("id:print-window"));
  await app.press("id:pd-open");
  await app.waitFor("id:print-sheet-1");
  await app.press("id:print-form-guide");
  await app.waitFor("id:print-guide-p1c50");
  expect(app.shows("id:print-hover-box")).toBe(false);
});

test("desktop: a field picked on the form page leaves no hover fill on the preview: its own box is outlined alone", async () => {
  const app = await open(DEMO, { width: 940, height: 900, platform: "macos" });
  await app.waitFor("id:print-sheet-1");
  await app.press("id:print-form-guide");
  // The pointer rests on a box of the preview, which hears no leave when the filer goes on to the form window.
  await app.hover("id:print-sheet-1");
  await app.waitFor("id:print-hover-fill");
  await app.press("id:pd-focus-form");
  await app.waitFor("id:print-guide-p1c50");
  expect(app.shows("id:print-hover-fill")).toBe(false);
});
