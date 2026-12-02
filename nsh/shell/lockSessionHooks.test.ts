// The owner lock's session reset is not a decision-table entry: the real lock entry must run the hooks that take taxpayer
// data down. desktopLockActions.test.ts proves close, hide, quit and the OS-lock decision call this same lockOwnerNow.
import { expect, test } from "nsh/test";
import { bir } from "../bir";
import { app } from ".";
import "../screens/print/host";
import { nativePrintPreviewShown } from "../screens/print/host";
import { newRecoveryKey, security } from "../screens/settings/securityState";

test("lockOwnerNow runs the session hooks: print previews close and the recovery key is gone", () => {
  bir.setup_helpdesk("1234");
  expect(bir.verify_admin_pin("1234")).toBe(true);
  newRecoveryKey();
  expect(security.recoveryKey()).not.toBeNull();
  nativePrintPreviewShown.set(true);

  const door = bir as unknown as { lock_now: () => boolean };
  const realLockNow = door.lock_now;
  door.lock_now = () => true;
  try {
    expect(app.lockOwnerNow()).toBe(true);
  } finally {
    door.lock_now = realLockNow;
  }

  expect(security.recoveryKey()).toBeNull();
  expect(nativePrintPreviewShown()).toBe(false);
});


test("signed-out lockOwnerNow is a no-op: no screen reset and no owner lock", () => {
  app.setCloudLocked(true);
  const gateBefore = app.ownerGate();
  let resets = 0;
  const off = app.onSessionChange(() => resets++);
  const door = bir as unknown as { lock_now: () => boolean };
  const realLockNow = door.lock_now;
  door.lock_now = () => {
    throw new Error("Sign in to Buwiz before using eBIRForms.");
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
