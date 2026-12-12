// Regression for #1044: the server's end can arrive while an amount is being typed. The pre-close save must put the
// focused box's pending text in the room without taking the keys out of the box; the post-close generation then locks.
// The guarantee is the text read before the acknowledgement where the normal save path accepts it, never keystrokes
// typed after that acknowledgement or a form whose finish() declines the save. The end/notice calls are faked inside
// the form fixture's own engine; the shell watcher, input path and room writes are real.
import { expect, open, test } from "nsh/test";
import { warmForms } from "../bir/testing";

warmForms();

const BOX = "id:fp-frm2551Qv2018:txt15";
const KEY = "frm2551Qv2018:txt15";
const readout = (page: { texts(): string[] }, name: string) => page.texts().find((t) => t.startsWith(`${name} `)) ?? `${name} `;

test("typing across the server-ending notice saves every digit in the room when the gate comes up, without a blur", async () => {
  const page = await open("../screens/form/FormPageAny.tsx", {
    width: 1440,
    height: 900,
    platform: "macos",
    host: { params: { formCode: "2551Q", year: 2025, period: 3, probeKey: KEY, observeLeave: true, serverEndingSave: true, serverNoticeHold: true, serverNoticeMs: 250 } },
  });
  await page.waitFor("text:BIR Form 2551Q");
  await page.press("id:fp-nav-2");
  await page.waitFor(BOX, { timeout: 15_000 });
  // The input path takes the focus itself, as a tap into the box would: a canvas press hit-tests the box's centre,
  // which a taller page can put below the fold on a loaded runner, while the focus the keys need never depends on layout.
  await page.clear(BOX);
  // Arm the server's end in the middle of typing. The fixture holds the watcher until the whole number is in the
  // box, then the second key starts the notice poll: the typing really crosses the armed end, while the acknowledgement
  // cutoff stays deterministic instead of depending on whether a loaded machine finished typing before a poll.
  await page.type(BOX, "1234");
  await page.keyboard.press("cmd+shift+f12");
  await page.type(BOX, "567.89");
  await page.waitUntil(() => page.value(BOX) === "1234567.89", { timeout: 15_000 });
  await page.keyboard.press("cmd+shift+f12");

  // First prove the notice path called the save at all; a skipped save must fail on this named probe, not hide
  // behind the still-open page's memory or a long acknowledgement wait.
  await page.waitFor("text:savecalls 1", { timeout: 10_000 });
  await page.waitFor("text:saveack 1", { timeout: 15_000 });
  // The acknowledgement is before the close: the non-blurring save ran, and the keys, caret and typed text stayed in the box.
  expect(page.value(BOX)).toBe("1234567.89");
  expect(readout(page, "blurs")).toBe("blurs ");
  expect(readout(page, "reads")).toBe(`reads ${KEY}`);
  expect(readout(page, "savecalls")).toBe("savecalls 1");
  expect(readout(page, "saveresults")).toBe("saveresults ok");
  expect(readout(page, "readcalls")).toBe("readcalls 1");

  // The room itself already holds the whole number before the close: a skipped pre-close save cannot hide behind
  // the still-open page's memory. Then the post-close generation closes the room and brings the gate.
  await page.waitFor("text:roomprobe 1,234,567.89", { timeout: 15_000 });
  await page.keyboard.press("cmd+shift+f12");
  await page.waitFor("text:cloudlocked true", { timeout: 15_000 });
  await page.waitFor("text:probe 1,234,567.89", { timeout: 15_000 });
}, 90_000);
