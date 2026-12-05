import { expect, test } from "nsh/test";
import { agentLockActive, desktopActionLocks, lifecycleLocks, lifecycleReturnLocks, lockWithSessionReset, ownerGateForLockState, screenLockLocks, screenLockPoll, wakeLocks } from "./lockEvents";

test("mobile background locks; desktop minimising or other background does not", () => {
  expect(lifecycleLocks("background", "ios")).toBe(true);
  expect(lifecycleLocks("background", "android")).toBe(true);
  expect(lifecycleLocks("background", "macos")).toBe(false);
  expect(lifecycleLocks("background", "windows")).toBe(false);
  expect(lifecycleLocks("background", "linux")).toBe(false);
  expect(lifecycleLocks("inactive", "ios")).toBe(false);
});

test("Android returning from any non-active state locks because background can be missed; iOS and desktop returns do not", () => {
  expect(lifecycleReturnLocks("background", "active", "android")).toBe(true);
  expect(lifecycleReturnLocks("background", "active", "ios")).toBe(false);
  expect(lifecycleReturnLocks("inactive", "active", "android")).toBe(true);
  expect(lifecycleReturnLocks("inactive", "active", "ios")).toBe(false);
  expect(lifecycleReturnLocks("active", "active", "android")).toBe(false);
  expect(lifecycleReturnLocks("background", "inactive", "android")).toBe(false);
  expect(lifecycleReturnLocks("background", "active", "macos")).toBe(false);
  expect(lifecycleReturnLocks("inactive", "active", "macos")).toBe(false);
});

test("a transient Android return while the app's own system proof sheet is pending does not lock", () => {
  // The OS proof sheet the app itself raised (owner/biometric) is what made the app inactive: its completion edge is
  // not a return from a hostile background, and locking there wipes the proof's own in-flight PIN so a correct PIN
  // comes back "Wrong PIN" (eBIRForms/eBIRForms#1056). A background return still locks, proof or not.
  expect(lifecycleReturnLocks("inactive", "active", "android", true)).toBe(false);
  expect(lifecycleReturnLocks("inactive", "active", "android", false)).toBe(true);
  expect(lifecycleReturnLocks("background", "active", "android", true)).toBe(true);
  expect(lifecycleReturnLocks("inactive", "active", "ios", true)).toBe(false);
});

test("a wake count change locks; the first read and no change do not", () => {
  expect(wakeLocks(0, 0)).toBe(false);
  expect(wakeLocks(4, 5)).toBe(true);
});

test("the first screen-lock count is only the baseline; a later change locks", () => {
  expect(screenLockLocks(null, 0)).toBe(false);
  expect(screenLockLocks(2, 2)).toBe(false);
  expect(screenLockLocks(2, 3)).toBe(true);
});

test("close, hide and quit lock; minimise alone does not", () => {
  expect(desktopActionLocks("close")).toBe(true);
  expect(desktopActionLocks("hide")).toBe(true);
  expect(desktopActionLocks("quit")).toBe(true);
  expect(desktopActionLocks("minimize")).toBe(false);
});

test("a filing-file credential never maps to Set PIN, and pinIsSet follows the owner PIN", () => {
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: true, has_credential: true, unlocked: false })).toEqual({ gate: "locked", pinIsSet: true });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: true, unlocked: false })).toEqual({ gate: "locked", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: false, unlocked: false })).toEqual({ gate: "set", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: true, needs_totp: true, totp_proven: false, unlocked: false })).toEqual({ gate: "locked", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: true, needs_totp: true, totp_proven: true, unlocked: false })).toEqual({ gate: "set", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: null, has_credential: false, unlocked: false })).toEqual({ gate: "locked", pinIsSet: false });
});

test("a locked older-file first PIN asks for proof until one is fresh; NoLock keeps today's Set PIN", () => {
  const base = { room_open: true, store_lost: false, has_pin: false, has_credential: false, unlocked: false };
  expect(ownerGateForLockState({ ...base, first_pin_proof_required: true, first_pin_proof_proven: false })).toEqual({ gate: "prove", pinIsSet: false });
  expect(ownerGateForLockState({ ...base, first_pin_proof_required: true, first_pin_proof_proven: true })).toEqual({ gate: "set", pinIsSet: false });
  expect(ownerGateForLockState({ ...base, first_pin_proof_required: true, first_pin_proof_proven: false, unlocked: true })).toEqual({ gate: "set", pinIsSet: false });
  expect(ownerGateForLockState({ ...base, first_pin_proof_required: false, first_pin_proof_proven: false })).toEqual({ gate: "set", pinIsSet: false });
});

test("the agent is locked during an owner lock", () => {
  expect(agentLockActive({ booted: true, cloudLocked: false, appLocked: false, ownerGate: "locked" })).toBe(true);
  expect(agentLockActive({ booted: true, cloudLocked: false, appLocked: false, ownerGate: "open" })).toBe(false);
});

test("a successful owner lock resets session screens; no lock does not", () => {
  let resets = 0;
  expect(lockWithSessionReset(() => false, () => resets++)).toBe(false);
  expect(resets).toBe(0);
  expect(lockWithSessionReset(() => true, () => resets++)).toBe(true);
  expect(resets).toBe(1);
});


test("the desktop screen-lock poll keeps the first count as baseline and calls the owner lock only on a later change", () => {
  const locks: string[] = [];
  const lock = () => locks.push("lock");
  expect(screenLockPoll(null, 4, lock)).toBe(4);
  expect(screenLockPoll(4, 4, lock)).toBe(4);
  expect(locks).toEqual([]);
  expect(screenLockPoll(4, 5, lock)).toBe(5);
  expect(locks).toEqual(["lock"]);
});
