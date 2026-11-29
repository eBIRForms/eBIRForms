// Bridge between the print preview window and the form page: clicking a cell on the preview
// scrolls to and focuses the matching input on the form page when open side by side.
import { Window } from "nsh/desktop";

export type FocusHandler = (id: string) => boolean;

let currentFocusHandler: FocusHandler | null = null;

export function registerFormFocusHandler(handler: FocusHandler | null) {
  currentFocusHandler = handler;
}

export function focusFromPreview(cellOrFieldId: string): boolean {
  if (!currentFocusHandler) return false;
  const ok = currentFocusHandler(cellOrFieldId);
  if (ok) {
    try {
      Window.get("main")?.focus();
    } catch {}
  }
  return ok;
}
