// One small decision table for the lock events the platforms report. Desktop background is ambiguous there: it can be a screen
// lock, a hide or only a minimise, and minimising alone must never lock. Mobile background is not ambiguous.
export type LockLifecycle = "active" | "inactive" | "background";
export type LockPlatform = "ios" | "android" | "macos" | "windows" | "linux" | "web";
export type LockDesktopAction = "hide" | "quit" | "close" | "minimize" | "lock";

/** Mobile going to the background locks; desktop lifecycle background alone never does. */
export function lifecycleLocks(state: LockLifecycle, platform: LockPlatform): boolean {
  return state === "background" && (platform === "ios" || platform === "android");
}

/** Android returning from any non-active state locks too: it can suspend before its stopped/background value reaches the shell, and a missed or dropped background callback never means the frame may be shown again unlocked. iOS uses inactive for its own sheets and pull-downs, so its return edge is not a lock proof. One exception: while the app's own OS proof sheet (owner/biometric) is still pending, a transient inactive-to-active edge is that sheet opening or answering, not a return from a hostile background — locking there wipes the proof's in-flight PIN so a correct PIN comes back "Wrong PIN". The same holds for the app's own system print preview while it is up for a live request (Android shows it as a translucent activity over the app, so the app is only inactive): its inactive-to-active edge is that preview ending, cancelled or printed. A return from real background locks either way. */
export function lifecycleReturnLocks(before: LockLifecycle, now: LockLifecycle, platform: LockPlatform, proofPending = false, printPreviewUp = false): boolean {
  if (before === "inactive" && now === "active" && (proofPending || printPreviewUp)) return false;
  return before !== "active" && now === "active" && platform === "android";
}

/** The return-lock decision on one lifecycle edge, with the app's own print preview given one return: Android's
 * inactive-to-active edge takes the preview's one-shot return token (takePreview clears it and says whether it was held), so a print
 * framework that never reports the request's end cannot keep later edges from locking. Other edges never take it. */
export function lifecycleReturnLocksOnce(before: LockLifecycle, now: LockLifecycle, platform: LockPlatform, proofPending: boolean, takePreview: () => boolean): boolean {
  const previewReturn = before === "inactive" && now === "active" && platform === "android" && takePreview();
  return lifecycleReturnLocks(before, now, platform, proofPending, previewReturn);
}

/** Shell's lock decision for one lifecycle change, with the app's own print preview's one-shot return token: Android's
 * inactive-to-active edge takes it (lifecycleReturnLocksOnce); a background edge or any locking edge drops it unused. */
export function lifecycleEdgeLocks(before: LockLifecycle, now: LockLifecycle, platform: LockPlatform, proofPending: boolean, previewReturn: { take(): boolean; drop(): void }): boolean {
  const locks = lifecycleReturnLocksOnce(before, now, platform, proofPending, previewReturn.take) || lifecycleLocks(now, platform);
  if (locks || now === "background") previewReturn.drop();
  return locks;
}

/** Whether the lock on this lifecycle change leaves the system print UI to the print framework instead of dismissing it:
 * only Android going to the background while the app's own print preview's return token is held (so what covers the app is
 * that print UI's own next screen: Save as PDF's file picker, the printer list, or Home). The room locks either way. */
export function lockKeepsSystemPrintUi(now: LockLifecycle, platform: LockPlatform, previewReturnHeld: boolean): boolean {
  return now === "background" && platform === "android" && previewReturnHeld;
}

/** Shell's keep decision on one lifecycle change: the lock keeps the system print UI while the app's own preview's return token is
 * held, or while a preview an earlier lock kept is still the system print UI the person is in (the app has not been active
 * since: Android reports the way back from the printer list or the file picker to that preview as inactive, not active). The
 * first switch to active ends that. */
export function lifecycleKeepsSystemPrintUi(now: LockLifecycle, platform: LockPlatform, printUi: { returnHeld(): boolean; kept(): boolean; clearKept(): void }): boolean {
  const keeps = lockKeepsSystemPrintUi(now, platform, printUi.returnHeld() || printUi.kept());
  if (now === "active") printUi.clearKept();
  return keeps;
}

/** Any wake count change locks before account data can be shown again. The initial read is not a wake. */
export function wakeLocks(before: number, now: number): boolean {
  return now !== before;
}

/** The first screen-lock count is the baseline; every later macOS screen lock/unlock change locks. */
export function screenLockLocks(before: number | null, now: number): boolean {
  return before !== null && now !== before;
}

/** The desktop poll's screen-lock step: update the baseline and invoke the owner lock only when the count changed. */
export function screenLockPoll(before: number | null, now: number, lock: () => void): number {
  if (screenLockLocks(before, now)) lock();
  return now;
}

/** Desktop close, hide and quit lock through the close decision; minimise and other actions do not. */
export function desktopActionLocks(action: LockDesktopAction): boolean {
  return action === "hide" || action === "quit" || action === "close";
}

/** The owner-lock decision and the PIN state exposed to packages B/C, from the host's lock state. */
export function ownerGateForLockState(state: {
  room_open: boolean;
  store_lost: boolean;
  has_pin: boolean | null;
  has_credential: boolean;
  needs_totp?: boolean;
  totp_proven?: boolean;
  first_pin_proof_required?: boolean;
  first_pin_proof_proven?: boolean;
  unlocked: boolean;
}): { gate: "open" | "set" | "locked" | "prove"; pinIsSet: boolean } {
  const pinIsSet = state.room_open && state.has_pin === true;
  if (!state.room_open) return { gate: "open", pinIsSet };
  if (state.store_lost) return { gate: "locked", pinIsSet };
  // A persisted client record redacts the owner's credential facts. Null is not "no PIN": it is unknown, and unknown is locked.
  if (state.has_pin === null) return { gate: "locked", pinIsSet: false };
  if (!state.has_pin) {
    if (state.needs_totp) return { gate: state.totp_proven ? "set" : "locked", pinIsSet };
    if (state.first_pin_proof_required && !state.unlocked && !state.first_pin_proof_proven) return { gate: "prove", pinIsSet };
    return { gate: state.has_credential ? "locked" : "set", pinIsSet };
  }
  return { gate: state.unlocked ? "open" : "locked", pinIsSet };
}

/** The agent is closed whenever any lock is up, including the owner-room lock. */
export function agentLockActive(state: { booted: boolean; cloudLocked: boolean; appLocked: boolean; ownerGate: string }): boolean {
  return !state.booted || state.cloudLocked || state.appLocked || state.ownerGate === "locked" || state.ownerGate === "prove";
}

/** A successful owner lock always resets session screens before the caller answers true. */
export function lockWithSessionReset(lock: () => boolean, resetSession: () => void): boolean {
  if (!lock()) return false;
  resetSession();
  return true;
}
