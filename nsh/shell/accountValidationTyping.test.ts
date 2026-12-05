// Regression for the validation tick that used to flush a focused edit: typing across it must lose no digit and never
// lose focus. The account call is faked; the real form fixture and input path are not.
import { expect, open, test } from "nsh/test";
import { bir } from "../bir";
import { flushNowDetailed } from "../screens/form/FormPage";
import { app, boot, startAccountValidationWatch } from "./app";

const pause = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

async function until(condition: () => boolean, what: string, cap = 5_000): Promise<void> {
  const end = Date.now() + cap;
  while (!condition()) {
    if (Date.now() > end) throw new Error(`never happened in ${cap} ms: ${what}`);
    await pause(5);
  }
}

let attempts = 0;
const fake = bir as unknown as Record<string, unknown>;
fake.cloud_account_refresh = async () => {
  attempts += 1;
  return { server_url: "", server_url_source: "", account_url: "", signed_in: true, email: null, user_id: null, offline: false, practice: false, detail: "" };
};

test("typing in an amount box across a validation tick keeps every digit and the focus", async () => {
  await boot(undefined, { firstRun: false });
  const page = await open("../screens/form/FormPageAny.tsx", {
    width: 1440,
    height: 900,
    platform: "macos",
    host: { params: { formCode: "2551Q", year: 2025, period: 3 } },
  });
  // The production FormView's leave hook, installed here because this fixture mounts FormPage directly: if validation
  // ever calls the leave hooks again, this flush is what blurs the box mid-number.
  const unhook = app.beforeLeave(async () => {
    await flushNowDetailed();
  });
  let stop = () => {};
  try {
    await page.waitFor("text:BIR Form 2551Q");
    await page.press("id:fp-nav-2");
    const box = "id:fp-frm2551Qv2018:txt15";
    await page.waitFor(box, { timeout: 15_000 });
    // `type` is the input-focus step on this kit line; `press` is for pressable controls.
    await page.type(box, "1");
    for (const ch of "2345") {
      await page.keyboard.press(ch);
      await page.waitUntil(() => (page.value(box) ?? "").endsWith(ch), { timeout: 1500 });
    }
    expect(page.value(box)).toBe("12345");

    const before = attempts;
    stop = startAccountValidationWatch(20);
    await until(() => attempts > before, "a validation tick while the amount is half typed");

    for (const ch of "67.89") {
      await page.keyboard.press(ch);
    }
    await page.waitUntil(() => page.value(box) === "1234567.89", { timeout: 3000 });
    expect(page.value(box)).toBe("1234567.89");
  } finally {
    stop();
    unhook();
  }
}, 30_000);
