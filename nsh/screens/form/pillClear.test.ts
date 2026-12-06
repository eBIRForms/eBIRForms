// The pill-clearance scroll never runs while the software keyboard is up: the 0.8 kit keeps the window its full size
// and owns the scroll around the focused input itself (its focus-driven padding and reveal); a programmatic scroll
// measured against the pane's full-height bottom raced it and left the tapped field in the keyboard zone on Android.
import { expect, test } from "nsh/test";
import { pillClearScrolls } from "./FormPage";

test("the pill-clearance scroll stands down while the keyboard is up", () => {
  expect(pillClearScrolls(0)).toBe(true);
  expect(pillClearScrolls(336)).toBe(false);
  expect(pillClearScrolls(1)).toBe(false);
});
