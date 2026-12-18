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

// What Android's print host answers when Shell tells it a lifecycle change. Only the edge to the background answers more than "none":
// "kept": the system print UI's own next screen covers the app (Save as PDF's file picker, the printer list), or its job was
//   already submitted; the lock keeps it for the print framework (the host decides from the top of the app's task);
// "left": the person left the preview itself (Home, Recents, screen off: the preview is the top of the app's task): it ended, its
//   PDF deleted, and the app's task removed, so Recents keeps nothing of it and the app opens on its lock;
// "none": no preview of the app is up.
export type SystemPrintUiAnswer = "kept" | "left" | "none";
export type SystemPrintUiLifecycle = "active" | "inactive" | "background";

// The keep for one lock: Shell sets it right before a background lock the host answered "kept" for. Every close that lock causes in
// the same turn (its session reset, the frame going away, the taxpayer leaving) then leaves the system print UI and its job to the
// print framework instead of dismissing it. It is cleared once that turn is over, so a later sign-out or session change closes as
// before. Any other lock releases a preview an earlier lock kept (releaseKeptSystemPrintUi).
let keepThroughThisLock = false;
let releaseKept: () => void = () => {};
let atLifecycle: (now: SystemPrintUiLifecycle) => SystemPrintUiAnswer = () => "none";

/** Shell, right before a lock that keeps the system print UI: the closes of this turn keep it. */
export function keepSystemPrintUiThroughThisLock(): void {
  keepThroughThisLock = true;
  setTimeout(() => {
    keepThroughThisLock = false;
  }, 0);
}

/** The print host registers what it answers on a lifecycle change (Android's). */
export function onSystemPrintUiLifecycle(answer: (now: SystemPrintUiLifecycle) => SystemPrintUiAnswer): void {
  atLifecycle = answer;
}

/** What Shell's keep decision asks, and what it forgets once no preview is up any more (the return token and the marker). */
export const systemPrintUi = {
  atLifecycle: (now: SystemPrintUiLifecycle): SystemPrintUiAnswer => atLifecycle(now),
  forget: (): void => {
    dropNativePrintPreviewReturn();
    nativePrintPreviewShown.set(null);
  },
};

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
  releaseKept();
}
