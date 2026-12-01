import { expect, test } from "nsh/test";
import { desktopActionLocks, lifecycleLocks, wakeLocks } from "./lockEvents";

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
