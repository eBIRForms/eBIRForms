import { expect, test } from "nsh/test";
import { replaceSystemNotificationCloseForTest, withdrawSystemNotifications } from "./systemNotifications";

test("sign-out withdrawal calls the platform's close-all once and a platform refusal stops nothing", async () => {
  let calls = 0;
  const restore = replaceSystemNotificationCloseForTest(async () => {
    calls++;
  });
  withdrawSystemNotifications();
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(calls).toBe(1);
  restore();

  const restoreRefusal = replaceSystemNotificationCloseForTest(async () => {
    throw new Error("no notification center");
  });
  withdrawSystemNotifications();
  await new Promise((resolve) => setTimeout(resolve, 0));
  restoreRefusal();
});
