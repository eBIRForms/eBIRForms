// The pure rules of the client sign-in screen, and the test authenticator against a published RFC 6238 vector.
import { expect, test } from "nsh/test";
import { pinLengthError, signInLine, signInTarget, wrongPin } from "./logic";
import { generatedSecret, totpCode } from "./testTotp";

test("the TIN names a taxpayer or says why not", () => {
  expect(signInTarget("00012")).toEqual({ error: "Type all 9 digits of the TIN." });
  expect(signInTarget("000000000")).toEqual({ root: "000000000" });
  expect(signInTarget("000123453")).toEqual({ root: "000123453" });
});

test("the sign-in line is TIN and PIN only", () => {
  expect(signInLine()).toBe("Enter your TIN and your PIN.");
});

test("PINs: length first, then which wrong answer", () => {
  expect(pinLengthError("12")).toBe("Type all 4 digits of the PIN.");
  expect(pinLengthError("1234")).toBe(null);
  expect(wrongPin(false)).toBe("Wrong TIN or PIN. Try again.");
  expect(wrongPin(true)).toBe("That taxpayer has no PIN yet. The owner can set one in Settings.");
});

test("the test authenticator gives RFC 6238's SHA-1 codes", () => {
  expect(totpCode("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", 59_000)).toBe("287082");
  expect(totpCode("GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ", 1_111_111_109_000)).toBe("081804");
  expect(generatedSecret()).toMatch(/^[A-Z2-7]{32}$/);
});
