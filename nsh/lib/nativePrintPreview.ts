// The app's own system print preview (iOS's print sheet, Android's print preview) while it is up for a live request. The print
// host sets the key when the Rust side reports that request's sheet up and clears it when the request ends (printed, cancelled,
// replaced by a newer request, the return left, a lock), so nothing else can set it: a preview this app did not open is never one.
// The test-only markers in App.tsx read it. Android's return lock reads its own one-shot return token instead (below), which the
// app ending its own request (a newer request replacing it, leaving the return) does not clear.
import { signal } from "nsh";

/** The key of the preview whose system print sheet is up for a live request, else null. */
export const nativePrintPreviewShown = signal<string | null>(null);

/** Whether the app's own system print preview is up for a live request. */
export function nativePrintPreviewUp(): boolean {
  return nativePrintPreviewShown() !== null;
}

// The return token: set when the app's own preview is reported shown, taken by Android's first inactive-to-active edge
// (which then does not lock), dropped by a background edge and by any lock. The app ending its own request (replaced by a
// newer one, the return left) keeps it: the app then dismisses its own preview, and that dismissal's edge is the return.
// Safe because while the token is set the app has had no return edge since its own preview came up, so it is still paused
// under that translucent preview: the next inactive-to-active edge can only be that preview going away, whoever dismissed
// it. Every way back to active either takes the token or locks (and drops it), so it cannot go stale. iOS never reads it.
let returnToken = false;

/** The print host's report of the preview whose system print sheet is up (null once none is): marks it for the e2e tree and,
 * for a shown preview, gives Android's return lock its one return from it. */
export function nativePrintPreviewReported(key: string | null): void {
  nativePrintPreviewShown.set(key);
  if (key !== null) returnToken = true;
}

/** Uses up the preview's one return: says whether the token was held, and clears it (and the shown key) if it was. */
export function takeNativePrintPreviewReturn(): boolean {
  if (!returnToken) return false;
  returnToken = false;
  nativePrintPreviewShown.set(null);
  return true;
}

/** Drops the return token unused: a background edge or a lock. */
export function dropNativePrintPreviewReturn(): void {
  returnToken = false;
}

/** Whether the return token is held (for tests). */
export function nativePrintPreviewReturnHeld(): boolean {
  return returnToken;
}

/** The token as the lock decision takes it. */
export const nativePrintPreviewReturn = { take: takeNativePrintPreviewReturn, drop: dropNativePrintPreviewReturn };

// The keep for one lock: Shell sets it right before Android's background lock while the token is held (lockKeepsSystemPrintUi).
// Every close that lock causes in the same turn (its session reset, the frame going away, the taxpayer leaving) then leaves the
// system print UI and its job to the print framework (Save as PDF's file picker, the printer list) instead of dismissing it.
// It is cleared once that turn is over, so a later sign-out or session change closes as before. Any other lock releases a
// preview an earlier lock kept (releaseKeptSystemPrintUi).
let keepThroughThisLock = false;
// A preview is kept and the app has not been active since: the person is still in that system print UI, which can send the
// app to the background again (the printer list, then Save as PDF's file picker; or backing out of the picker and saving),
// and that lock keeps it too. Cleared by the first switch to active, any lock that does not keep, and any close outside a
// keeping lock's turn (a sign-out, a session change).
let printUiKept = false;
let releaseKept: () => void = () => {};

/** Shell, right before a lock that keeps the system print UI: the closes of this turn keep it. */
export function keepSystemPrintUiThroughThisLock(): void {
  keepThroughThisLock = true;
  printUiKept = true;
  setTimeout(() => {
    keepThroughThisLock = false;
  }, 0);
}

/** Whether a preview is kept and the app has not been active since. */
export function systemPrintUiKept(): boolean {
  return printUiKept;
}

/** The kept system print UI is behind the person: the app was active again, or a close did not keep it. */
export function clearSystemPrintUiKept(): void {
  printUiKept = false;
}

/** What Shell's keep decision reads and clears. */
export const systemPrintUi = { returnHeld: nativePrintPreviewReturnHeld, kept: systemPrintUiKept, clearKept: clearSystemPrintUiKept };

/** The print host, on each close: whether it is caused by a lock that keeps the system print UI. */
export function systemPrintUiKeptByThisLock(): boolean {
  return keepThroughThisLock;
}

/** The print host registers how a kept preview is released. */
export function onReleaseKeptSystemPrintUi(release: () => void): void {
  releaseKept = release;
}

/** Shell, on any lock that does not keep: a preview an earlier lock kept is released (disposed if still unsubmitted). */
export function releaseKeptSystemPrintUi(): void {
  printUiKept = false;
  releaseKept();
}
