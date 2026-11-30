// #744(b): the menu's Sign Out must finish the form's forced leave-and-save work before the account session is revoked.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { createDemoTaxpayer, DEMO, warmForms } from "../../bir/testing";
import { app, boot } from "../../shell/app";
import { perform, setSignOutHandler } from "../../shell/desktop/actions";
import { dismissToast, toastMessages } from "../../ui";
import { signOut as settingsSignOut } from "../settings/cloud";
import { flushNow, flushNowDetailed, FormSession, type FormTarget, type SessionHooks } from "./session";

warmForms();

const at = (formCode: string, year: number, period: number): FormTarget => ({ tin: DEMO.tin, formCode, year, period, mode: "return" });
const pause = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));
let prepared = false;

function prepareAdmin(): void {
  createDemoTaxpayer();
  if (prepared) return;
  bir.setup_solo("000123453");
  bir.set_admin_pin("1234");
  prepared = true;
}

async function until(ok: () => boolean, what: string): Promise<void> {
  for (let i = 0; i < 600; i++) {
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
  prepareAdmin();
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

test("menu Sign Out keeps a refused amount save's warning on the gate", async () => {
  prepareAdmin();
  await boot(undefined, { firstRun: false });
  app.startSession({ kind: "admin" });
  dismissToast();

  const key = "frm2551Qv2018:txt15";
  const target = at("2551Q", 2019, 1);
  const first = new FormSession(target);
  expect(await first.open()).toBe(null);
  await first.idle();
  const said: string[] = [];
  const hooks: SessionHooks = {
    toast: (message, o) => {
      said.push(message);
      return app.toast(message, o?.icon, o?.action);
    },
  };
  const second = new FormSession(target, hooks);
  expect(await second.open()).toBe(null);
  await second.idle();

  // first saves after second opened, so second's forced save is refused as stale.
  first.edit(key, "100");
  expect(await first.flushNow()).toBe(true);
  leavingBox(second, key, "1500", "1500.50");

  const order: string[] = [];
  const stop = app.beforeLeave(async () => {
    const flushed = await flushNowDetailed();
    return flushed.failures.length ? { keepToasts: flushed.failures } : undefined;
  });
  const door = bir as unknown as { cloud_account_sign_out: typeof bir.cloud_account_sign_out };
  const realSignOut = door.cloud_account_sign_out;
  door.cloud_account_sign_out = (() => {
    order.push("revoke");
    return Promise.resolve({ server_url: "", server_url_source: "", account_url: "", signed_in: false, email: null, user_id: null, offline: false, practice: false, detail: "" });
  }) as typeof bir.cloud_account_sign_out;
  try {
    setSignOutHandler(() => settingsSignOut(true));
    app.toast("Item 15: you typed 100.00; the return holds 99.00.", "triangle-alert");
    perform("sign-out", "macos");
    await until(() => app.cloudLocked() && toastMessages().some((message) => message.includes("already stored")), "the kept refusal warning");
    expect(order).toContain("revoke");
    expect(said.some((message) => message.includes("already stored"))).toBe(true);
    expect(toastMessages().some((message) => message.includes("you typed 100.00"))).toBe(false);
  } finally {
    setSignOutHandler(null);
    door.cloud_account_sign_out = realSignOut;
    stop();
    first.dispose();
    second.dispose();
  }
}, 30_000);

test("Settings Sign Out runs the same leave flush before the revoke", async () => {
  prepareAdmin();
  await boot(undefined, { firstRun: false });
  app.startSession({ kind: "admin" });

  const order: string[] = [];
  const stop = app.beforeLeave(async () => {
    order.push("leave flush");
  });
  const door = bir as unknown as { cloud_account_sign_out: typeof bir.cloud_account_sign_out };
  const realSignOut = door.cloud_account_sign_out;
  door.cloud_account_sign_out = (() => {
    order.push("revoke");
    return Promise.resolve({ server_url: "", server_url_source: "", account_url: "", signed_in: false, email: null, user_id: null, offline: false, practice: false, detail: "" });
  }) as typeof bir.cloud_account_sign_out;
  try {
    await settingsSignOut();
    expect(order).toEqual(["leave flush", "revoke"]);
  } finally {
    door.cloud_account_sign_out = realSignOut;
    stop();
  }
}, 30_000);
