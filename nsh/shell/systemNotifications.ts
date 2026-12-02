// The shell's one withdrawal point for system notifications. The identifier belongs to the event,
// never to an account, so signing out closes every banner the app posted rather than trying to infer ownership.
import { Notifications, signal } from "nsh";

type CloseAll = () => Promise<void>;

let closeAllImpl: CloseAll = () => Notifications.closeAll();
const withdrawalCount = signal(0);

/** How many account-ending withdrawals this run asked for; the fixture readout prints it as proof. */
export function systemNotificationWithdrawals(): number {
  return withdrawalCount();
}

/** Remove delivered and pending system banners when account access ends. Best effort: an unsigned/headless dev host may have none. */
export function withdrawSystemNotifications(): void {
  withdrawalCount.set(withdrawalCount() + 1);
  void closeAllImpl().catch(() => {
    // A platform without a notification center (or an unpackaged dev host) cannot withdraw them;
    // the platform pages name that limit. Signing out must never fail for it.
  });
}

/** A test spy for the one platform call; restoring matters because modules live for the whole test file. */
export function replaceSystemNotificationCloseForTest(closeAll: CloseAll): () => void {
  const before = closeAllImpl;
  closeAllImpl = closeAll;
  return () => {
    closeAllImpl = before;
  };
}
