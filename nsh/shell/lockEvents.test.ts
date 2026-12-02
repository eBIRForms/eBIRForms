import { expect, test } from "nsh/test";
import { agentLockActive, desktopActionLocks, desktopScreenLocks, lifecycleLocks, lockWithSessionReset, ownerGateForLockState, screenLockLocks, wakeLocks } from "./lockEvents";

test("mobile background locks; desktop minimising or other background does not", () => {
  expect(lifecycleLocks("background", "ios")).toBe(true);
  expect(lifecycleLocks("background", "android")).toBe(true);
  expect(lifecycleLocks("background", "macos")).toBe(false);
  expect(lifecycleLocks("background", "windows")).toBe(false);
  expect(lifecycleLocks("background", "linux")).toBe(false);
  expect(lifecycleLocks("inactive", "ios")).toBe(false);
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

test("only a Windows background the OS says is the locked screen locks", () => {
  expect(desktopScreenLocks("background", "windows", true)).toBe(true);
  expect(desktopScreenLocks("background", "windows", false)).toBe(false);
  expect(desktopScreenLocks("background", "macos", true)).toBe(false);
  expect(desktopScreenLocks("background", "linux", true)).toBe(false);
  expect(desktopScreenLocks("inactive", "windows", true)).toBe(false);
  expect(desktopScreenLocks("active", "windows", true)).toBe(false);
});

test("a filing-file credential never maps to Set PIN, and pinIsSet follows the owner PIN", () => {
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: true, has_credential: true, unlocked: false })).toEqual({ gate: "locked", pinIsSet: true });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: true, unlocked: false })).toEqual({ gate: "locked", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: false, unlocked: false })).toEqual({ gate: "set", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: true, needs_totp: true, totp_proven: false, unlocked: false })).toEqual({ gate: "locked", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: true, needs_totp: true, totp_proven: true, unlocked: false })).toEqual({ gate: "set", pinIsSet: false });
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
