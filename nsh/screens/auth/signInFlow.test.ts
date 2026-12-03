// The account gate's own state transition resets the sign-in flow, whichever route set it: the menu or
// Settings sign-out, the account-open poll, or the host's server-ended notice. The UI proof is gate.test.tsx.
import { expect, test } from "nsh/test";
import { app } from "../../shell";
import { signInFlow } from "./signInFlow";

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
