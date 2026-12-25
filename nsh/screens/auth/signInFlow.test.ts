// The account gate's own state transition resets the sign-in flow, whichever route set it: the menu or
// Settings sign-out, the account-open poll, or the host's server-ended notice. And what the code page's two lines say at each
// second of a code, for both answers of the server: 300 seconds and a new code after 300, 600 seconds and a new code after 60.
// The UI proof is gate.test.tsx.
import { expect, test } from "nsh/test";
import type { CloudEmailStep } from "../../bir";
import { app } from "../../shell";
import { codeSaid, emailSaid, hostEmailPath, lifeWords, newestLine, pageOf, resendLabel, type Said, signInFlow } from "./signInFlow";

const NO_EMAIL_YET = "No email yet? Check your spam or junk folder.";
const EXPIRED = "This code has expired. Send a new code to try again.";
const RAN_OUT = "Your code has expired. Continue to get a new one.";

/** The code page of a code sent at 0 that works for `life` seconds, a new one after `wait`. */
function codePageOf(life: number, wait: number, said: Said | null = null) {
  const request = { email: "juana@example.com", length: 6, life, sentAt: 0, expiresAt: life * 1000, resendAt: wait * 1000 };
  return { kind: "code" as const, request, checking: false, resending: false, said, tooMany: false };
}

test("the cloud-gate signal itself empties the previous account's email and withdraws its notices once", () => {
  signInFlow.reset();
  const withdrawals = app.systemNotificationWithdrawals();
  app.setCloudLocked(false);
  signInFlow.setEmail("juana@example.com");
  app.setCloudLocked(true);
  expect(signInFlow.emailText()).toBe("");
  expect(app.systemNotificationWithdrawals()).toBe(withdrawals + 1);
  app.setCloudLocked(true);
  expect(app.systemNotificationWithdrawals()).toBe(withdrawals + 1);
  app.setCloudLocked(false);
});

for (const [life, wait, words, countdown] of [
  [300, 300, "5 minutes", "Send a new code in 5:00"],
  [600, 60, "10 minutes", "Send a new code in 1:00"],
] as const) {
  test(`a code for ${words}, a new one after ${wait} seconds: how long it works, and where its mail may be after half a minute`, () => {
    const page = codePageOf(life, wait);
    expect(newestLine(page.request)).toBe(`Only the newest code works, for ${words}.`);
    expect(resendLabel(page.request, 0)).toBe(countdown);
    expect(resendLabel(page.request, wait * 1000)).toBe("Send a new code");
    expect(codeSaid(page, 0, false)).toBe(null);
    expect(codeSaid(page, 29_999, false)).toBe(null);
    // From half a minute until the code runs out, whether or not a new one can be sent yet.
    for (const at of [30_000, 60_000, life * 1000 - 1]) expect(codeSaid(page, at, false)).toEqual({ text: NO_EMAIL_YET, danger: false });
    expect(codeSaid(page, life * 1000, false)).toEqual({ text: EXPIRED, danger: true });
    // Digits in the boxes: the mail is there.
    expect(codeSaid(page, 30_000, true)).toBe(null);
  });
}

test("what went wrong keeps its words; the line about a new code gives way to where its mail may be, then to the expiry", () => {
  const wrong: Said = { text: "That code is not right. 4 tries left.", danger: true };
  for (const at of [0, 30_000, 600_000]) expect(codeSaid(codePageOf(600, 60, wrong), at, false)).toEqual(wrong);
  const sent: Said = { text: "We sent a new code to juana@example.com.", danger: false };
  const page = codePageOf(600, 60, sent);
  expect(codeSaid(page, 29_999, false)).toEqual(sent);
  expect(codeSaid(page, 30_000, false)?.text).toBe(NO_EMAIL_YET);
  expect(codeSaid(page, 600_000, false)?.text).toBe(EXPIRED);
});

test("a code's time in words: whole minutes, never more than it has", () => {
  expect([600, 300, 299, 120, 119, 60, 59, 2, 1].map(lifeWords)).toEqual([
    "10 minutes", "5 minutes", "4 minutes", "2 minutes", "1 minute", "1 minute", "59 seconds", "2 seconds", "1 second",
  ]);
});

test("a kept request opens the code page with its own times; one whose code ran out opens the email page and says why, once", () => {
  const step = (kind: CloudEmailStep["step"], left: number, resend: number): CloudEmailStep => ({
    step: kind, email: "juana@example.com", code_length: 6, expires_in: left, code_life: 600, resend_in: resend, message: null, retry_after: null,
  });
  const kept: (CloudEmailStep | null)[] = [step("code", 560, 20), step("expired", 0, 0), null];
  signInFlow.useEmailPath({ ...hostEmailPath, pending: () => kept.shift() ?? null });
  const restored = () => {
    signInFlow.reset();
    signInFlow.restore();
    return signInFlow.state();
  };
  try {
    // Sent 40 seconds ago: ten minutes in all, and time to look in the spam folder.
    const code = restored();
    if (code.kind !== "code") throw new Error(code.kind);
    expect(newestLine(code.request)).toBe("Only the newest code works, for 10 minutes.");
    expect(codeSaid(code, Date.now(), false)?.text).toBe(NO_EMAIL_YET);
    const late = restored();
    expect(pageOf(late, signInFlow.emailOpen())).toBe("email");
    expect(emailSaid(late)).toEqual({ text: RAN_OUT, danger: false });
    expect(signInFlow.emailText()).toBe("juana@example.com");
    const after = restored();
    expect(pageOf(after, signInFlow.emailOpen())).toBe("start");
    expect(signInFlow.emailText()).toBe("");
  } finally {
    signInFlow.useEmailPath(hostEmailPath);
    signInFlow.reset();
  }
});
