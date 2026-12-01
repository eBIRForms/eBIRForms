// One small decision table for the lock events the platforms report. Desktop background is ambiguous there: it can be a screen
// lock, a hide or only a minimise, and minimising alone must never lock. Mobile background is not ambiguous.
export type LockLifecycle = "active" | "inactive" | "background";
export type LockPlatform = "ios" | "android" | "macos" | "windows" | "linux" | "web";
export type LockDesktopAction = "hide" | "quit" | "close" | "minimize" | "lock";

/** Mobile going to the background locks; desktop lifecycle background alone never does. */
export function lifecycleLocks(state: LockLifecycle, platform: LockPlatform): boolean {
  return state === "background" && (platform === "ios" || platform === "android");
}

/** Any wake count change locks before account data can be shown again. The initial read is not a wake. */
export function wakeLocks(before: number, now: number): boolean {
  return now !== before;
}

/** Desktop close, hide and quit lock through the close decision; minimise and other actions do not. */
export function desktopActionLocks(action: LockDesktopAction): boolean {
  return action === "hide" || action === "quit" || action === "close";
}
