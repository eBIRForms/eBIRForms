import { expect, test } from "nsh/test";
import { agentLockActive, desktopActionLocks, desktopScreenLocks, lifecycleLocks, lockWithSessionReset, ownerGateForLockState, wakeLocks, windowsScreenLockPollDelay } from "./lockEvents";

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

test("close, hide and quit lock; minimise alone does not", () => {
  expect(desktopActionLocks("close")).toBe(true);
  expect(desktopActionLocks("hide")).toBe(true);
  expect(desktopActionLocks("quit")).toBe(true);
  expect(desktopActionLocks("minimize")).toBe(false);
});

test("a Windows session lock locks in every lifecycle; other desktop platforms do not", () => {
  expect(desktopScreenLocks("windows", true)).toBe(true);
  expect(desktopScreenLocks("windows", false)).toBe(false);
  expect(desktopScreenLocks("macos", true)).toBe(false);
  expect(desktopScreenLocks("linux", true)).toBe(false);
});

test("a refused Windows session lock backs the poll off from the foreground interval", () => {
  expect(windowsScreenLockPollDelay(0)).toBe(500);
  expect(windowsScreenLockPollDelay(1)).toBe(1000);
  expect(windowsScreenLockPollDelay(2)).toBe(2000);
  expect(windowsScreenLockPollDelay(6)).toBe(30_000);
  expect(windowsScreenLockPollDelay(20)).toBe(30_000);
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
