// Regression for #1044: the server's end can arrive while an amount is being typed. The pre-close save must put the
// focused box's pending text in the room without taking the keys out of the box; the post-close generation then locks.
// The end/notice calls are faked inside the form fixture's own engine; the shell watcher, input path and room writes are real.
import { expect, open, test } from "nsh/test";

const BOX = "id:fp-frm2551Qv2018:txt15";
const KEY = "frm2551Qv2018:txt15";
const readout = (page: { texts(): string[] }, name: string) => page.texts().find((t) => t.startsWith(`${name} `)) ?? `${name} `;

test("typing across the server-ending notice saves every digit in the room when the gate comes up, without a blur", async () => {
  const page = await open("../screens/form/FormPageAny.tsx", {
    width: 1440,
    height: 900,
    platform: "macos",
    host: { params: { formCode: "2551Q", year: 2025, period: 3, probeKey: KEY, observeLeave: true, serverEndingSave: true, serverNoticeMs: 700 } },
  });
  await page.waitFor("text:BIR Form 2551Q");
  await page.press("id:fp-nav-2");
  await page.waitFor(BOX, { timeout: 15_000 });
  await page.press(BOX);
  for (const ch of "12345") {
    await page.keyboard.press(ch);
    await page.waitUntil(() => (page.value(BOX) ?? "").endsWith(ch), { timeout: 1500 });
  }
  expect(page.value(BOX)).toBe("12345");

  // Arm the server's end without moving the keys, then finish the number before the watcher's next tick reads it.
  await page.keyboard.press("cmd+shift+f12");
  for (const ch of "67.89") await page.keyboard.press(ch);
  await page.waitUntil(() => page.value(BOX) === "1234567.89", { timeout: 3000 });

  await page.waitFor("text:saveack 1", { timeout: 5000 });
  // The acknowledgement is before the close: the non-blurring save ran, and the keys, caret and typed text stayed in the box.
  expect(page.value(BOX)).toBe("1234567.89");
  expect(readout(page, "blurs")).toBe("blurs ");
  expect(readout(page, "reads")).toBe(`reads ${KEY}`);
  expect(readout(page, "savecalls")).toBe("savecalls 1");
  expect(readout(page, "saveresults")).toBe("saveresults ok");
  expect(readout(page, "readcalls")).toBe("readcalls 1");

  // Only the post-close generation brings the gate. By then every digit typed across the notice is in the room.
  await page.keyboard.press("cmd+shift+f12");
  await page.waitFor("text:cloudlocked true", { timeout: 5000 });
  await page.waitFor("text:probe 1,234,567.89", { timeout: 5000 });
}, 30_000);
