// #744(b): the menu's Sign Out must finish the form's forced leave-and-save work before the account session is revoked.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { createDemoTaxpayer, DEMO, warmForms } from "../../bir/testing";
import { app, boot } from "../../shell/app";
import { perform, setSignOutHandler } from "../../shell/desktop/actions";
import { flushNow, FormSession, type FormTarget } from "./session";

warmForms();

const at = (formCode: string, year: number, period: number): FormTarget => ({ tin: DEMO.tin, formCode, year, period, mode: "return" });
const pause = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

async function until(ok: () => boolean, what: string): Promise<void> {
  for (let i = 0; i < 100; i++) {
    if (ok()) return;
    await pause(25);
  }
  throw new Error(`timed out waiting for ${what}`);
}

/** A focused amount box whose synchronous leave reports what the box reads, as fields.tsx's money control does. */
function leavingBox(s: FormSession, key: string, live: string, reads: string): void {
  let focused = true;
  s.registerLeave(key, () => {
    if (!focused) return;
    focused = false;
    s.edit(key, reads);
    s.blur(key);
  });
  s.focus(key);
  s.edit(key, live);
}

test("menu Sign Out saves a focused amount before the sign-out handler", async () => {
  createDemoTaxpayer();
  bir.setup_solo("000123453");
  bir.set_admin_pin("1234");
  await boot(undefined, { firstRun: false });
  app.startSession({ kind: "admin" });
  expect(app.chromeVisible()).toBe(true);

  const key = "frm2551Qv2018:txt15";
  const target = at("2551Q", 2018, 1);
  const s = new FormSession(target);
  expect(await s.open()).toBe(null);
  await s.idle();

  const order: string[] = [];
  const stop = app.beforeLeave(async () => {
    await flushNow();
    order.push("form flush done");
  });
  const door = bir as unknown as { screen_form_save: typeof bir.screen_form_save };
  const realSave = door.screen_form_save;
  let back: FormSession | undefined;
  try {
    door.screen_form_save = ((...args: Parameters<typeof bir.screen_form_save>) => {
      order.push("form save");
      return realSave(...args);
    }) as typeof bir.screen_form_save;
    leavingBox(s, key, "1500", "1500.50");
    setSignOutHandler(() => {
      order.push("sign-out handler");
    });
    perform("sign-out", "macos");
    await until(() => order.includes("sign-out handler"), "the sign-out handler");
    expect(order).toEqual(["form save", "form flush done", "sign-out handler"]);

    s.dispose();
    back = new FormSession(target);
    expect(await back.open()).toBe(null);
    await back.idle();
    expect(back.valueOf(key)).toBe("1,500.50");
  } finally {
    door.screen_form_save = realSave;
    setSignOutHandler(null);
    stop();
    s.dispose();
    back?.dispose();
  }
}, 30_000);
