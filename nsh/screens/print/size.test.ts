import { expect, test } from "nsh/test";
import { testPreviewSize } from "./size";

test("a test environment may name the print preview's capture size", () => {
  expect(testPreviewSize("1440x900", true)).toEqual({ width: 1440, height: 900 });
});

test("the shipped app never takes a print preview size from the environment", () => {
  expect(testPreviewSize("1440x900", false)).toBe(null);
});

test("a malformed print preview size falls back to the display fit", () => {
  for (const raw of [undefined, "", "1440", "1440X900", "0x900", "1440x0", "1440x900x1"]) {
    expect(testPreviewSize(raw, true)).toBe(null);
  }
});
