import { describe, expect, test } from "nsh/test";
import { shellChromeVisible } from "./chrome_gate";
import type { ChromeState } from "./chrome_gate";

const ready: ChromeState = {
  booted: true,
  cloudLocked: false,
  appLocked: false,
};

describe("shellChromeVisible", () => {
  test("a booted, unlocked app shows its chrome", () => {
    expect(shellChromeVisible(ready)).toBe(true);
  });
  test("nothing shows before boot, behind the account gate, or on the sign-in screen", () => {
    expect(shellChromeVisible({ ...ready, booted: false })).toBe(false);
    expect(shellChromeVisible({ ...ready, cloudLocked: true })).toBe(false);
    expect(shellChromeVisible({ ...ready, appLocked: true })).toBe(false);
  });
});
