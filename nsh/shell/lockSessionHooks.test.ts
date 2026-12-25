// The owner lock's session reset is not a decision-table entry: the real lock entry must run the hooks that take taxpayer
// data down. desktopLockActions.test.ts proves close, hide, quit and the OS-lock decision call this same lockOwnerNow.
import { expect, test } from "nsh/test";
import { bir } from "../bir";
import { createDemoTaxpayer, DEMO, warmForms } from "../bir/testing";
import { app } from ".";
import "../screens/print/host";
import { nativePrintPreviewShown } from "../screens/print/host";
import { newRecoveryKey, security } from "../screens/settings/securityState";
import { formUi } from "../screens/form/formUi";
import { FormSession, type FormTarget } from "../screens/form/session";

warmForms();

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

test("lockOwnerNow saves the open form's debounced amount before locking the host room", async () => {
  createDemoTaxpayer();
  const key = "frm2551Qv2018:txt15";
  const target: FormTarget = { tin: DEMO.tin, formCode: "2551Q", year: 2020, period: 1, mode: "return" };
  const s = new FormSession(target);
  expect(await s.open()).toBe(null);
  await s.idle();
  leavingBox(s, key, "1500", "1500.50");

  const order: string[] = [];
  const detach = formUi.attach({
    pillShown: () => true,
    step: () => {},
    leaveFocused: () => void s.flushNowSync(),
  });
  const door = bir as unknown as { lock_now: () => boolean; screen_form_save: typeof bir.screen_form_save };
  const realLockNow = door.lock_now;
  const realSave = door.screen_form_save;
  let back: FormSession | undefined;
  try {
    door.screen_form_save = ((...args: Parameters<typeof bir.screen_form_save>) => {
      order.push("form save");
      return realSave(...args);
    }) as typeof bir.screen_form_save;
    door.lock_now = () => {
      order.push("host lock");
      return true;
    };
    expect(app.lockOwnerNow()).toBe(true);
    expect(order).toEqual(["form save", "host lock"]);

    s.dispose();
    back = new FormSession(target);
    expect(await back.open()).toBe(null);
    await back.idle();
    expect(back.valueOf(key)).toBe("1,500.50");
  } finally {
    door.screen_form_save = realSave;
    door.lock_now = realLockNow;
    detach();
    s.dispose();
    back?.dispose();
  }
});

test("lockOwnerNow runs the session hooks: print previews close and the recovery key is gone", () => {
  bir.setup_helpdesk("1234");
  expect(bir.verify_admin_pin("1234")).toBe(true);
  newRecoveryKey();
  expect(security.recoveryKey()).not.toBeNull();
  nativePrintPreviewShown.set("lock-test");

  const door = bir as unknown as { lock_now: () => boolean };
  const realLockNow = door.lock_now;
  door.lock_now = () => true;
  try {
    expect(app.lockOwnerNow()).toBe(true);
  } finally {
    door.lock_now = realLockNow;
  }

  expect(security.recoveryKey()).toBeNull();
  expect(nativePrintPreviewShown()).toBeNull();
});


test("signed-out lockOwnerNow is a no-op: no screen reset and no owner lock", () => {
  app.setCloudLocked(true);
  const gateBefore = app.ownerGate();
  let resets = 0;
  const off = app.onSessionChange(() => resets++);
  const door = bir as unknown as { lock_now: () => boolean };
  const realLockNow = door.lock_now;
  door.lock_now = () => {
    throw new Error("Sign in to Buwiz before using Buwiz Forms.");
  };
  try {
    expect(app.lockOwnerNow()).toBe(false);
  } finally {
    door.lock_now = realLockNow;
    off();
    app.setCloudLocked(false);
  }
  expect(app.ownerGate()).toBe(gateBefore);
  expect(resets).toBe(0);
});
