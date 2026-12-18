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
