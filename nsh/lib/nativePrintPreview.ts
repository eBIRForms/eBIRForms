// The app's own system print preview (iOS's print sheet, Android's print preview) while it is up for a live request. The print
// host sets the key when the Rust side reports that request's sheet up and clears it when the request ends (printed, cancelled,
// replaced by a newer request, the return left, a lock), so nothing else can set it: a preview this app did not open is never one.
// The test-only markers in App.tsx read it, and Android's return lock lets the preview's own inactive-to-active edge through, once:
// that edge uses it up (see takeNativePrintPreviewReturn).
import { signal } from "nsh";

/** The key of the preview whose system print sheet is up for a live request, else null. */
export const nativePrintPreviewShown = signal<string | null>(null);

/** Whether the app's own system print preview is up for a live request. */
export function nativePrintPreviewUp(): boolean {
  return nativePrintPreviewShown() !== null;
}

/** Uses up the preview's one return: Android shows it as a translucent activity, so the app turning active again means it is
 * gone, whether or not the print framework ever reports that request's end. Clears the key and says whether it was up. */
export function takeNativePrintPreviewReturn(): boolean {
  if (nativePrintPreviewShown() === null) return false;
  nativePrintPreviewShown.set(null);
  return true;
}
