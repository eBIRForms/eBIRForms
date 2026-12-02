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

/** Windows locks on its own screen lock only: the OS must say the session is locked, because desktop background can also be a minimise. */
export function desktopScreenLocks(platform: LockPlatform, sessionLocked: boolean): boolean {
  return platform === "windows" && sessionLocked;
}

/** Windows screen-lock poll delay after `refusals` refused locks: the unanswered state backs off instead of polling forever at the foreground interval. */
export function windowsScreenLockPollDelay(refusals: number): number {
  if (refusals <= 0) return 500;
  return Math.min(30_000, 500 * 2 ** refusals);
}

/** The owner-lock decision and the PIN state exposed to packages B/C, from the host's lock state. */
export function ownerGateForLockState(state: {
  room_open: boolean;
  store_lost: boolean;
  has_pin: boolean;
  has_credential: boolean;
  needs_totp?: boolean;
  totp_proven?: boolean;
  unlocked: boolean;
}): { gate: "open" | "set" | "locked"; pinIsSet: boolean } {
  const pinIsSet = state.room_open && state.has_pin;
  if (!state.room_open) return { gate: "open", pinIsSet };
  if (state.store_lost) return { gate: "locked", pinIsSet };
  if (!state.has_pin) {
    if (state.needs_totp) return { gate: state.totp_proven ? "set" : "locked", pinIsSet };
    return { gate: state.has_credential ? "locked" : "set", pinIsSet };
  }
  return { gate: state.unlocked ? "open" : "locked", pinIsSet };
}

/** The agent is closed whenever any lock is up, including the owner-room lock. */
export function agentLockActive(state: { booted: boolean; cloudLocked: boolean; appLocked: boolean; ownerGate: string }): boolean {
  return !state.booted || state.cloudLocked || state.appLocked || state.ownerGate === "locked";
}

/** A successful owner lock always resets session screens before the caller answers true. */
export function lockWithSessionReset(lock: () => boolean, resetSession: () => void): boolean {
  if (!lock()) return false;
  resetSession();
  return true;
}
