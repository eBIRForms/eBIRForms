// The one place the print preview reaches the Rust side: the `Print` module of `src/print.rs` (`ebirforms/native`).
// The preview is not a door function (it is not in `nsh/bir`): a window, a PDF and the system print panel are the
// desktop glue's, so its host (host.tsx) and its window (PreviewWindow.tsx) import `Print` from here and nowhere else.
import { Print } from "ebirforms/native";
import type { PdfProbe, PrintEvent, SheetCell, SheetOp, SheetOpsDocument, SheetOpsPage } from "ebirforms/native";

export { Print };
export const hasNativePreview = Print.nativePreview();
export type { PdfProbe, PrintEvent, SheetCell, SheetOp, SheetOpsDocument, SheetOpsPage };

/**
 * A path for Save as PDF that stands in for the save panel. Only a test sets it (a fixture); the Rust side ignores
 * it outside a test environment (EBIR_TEST_ENV), so the person is always asked in the real app.
 */
export const testing: { savePath: string | undefined } = { savePath: undefined };

/** What the window's buttons do: the real ones, or a test's. */
export interface PrintActions {
  /** Makes the PDF and shows the system print panel on the preview window `windowId` names: false when the
   * system says the person cancelled. */
  print(key: string, windowId: string | null): Promise<boolean>;
  /** Makes the PDF and saves it where the save panel says: the path, or null when cancelled. */
  savePdf(key: string): Promise<string | null>;
  /** The preview's committed sheet as bir-sheet PageOps, the single data-driven drawing path. */
  sheetOps?(key: string): Promise<SheetOpsDocument>;
  /** The person pressed Cancel on a wait for `what` ("Print", "Save as PDF"): the app's log gets a line. */
  stoppedWaiting?(what: string): void;
  /** Whether the system print panel is currently attached to `windowId`. */
  panelShown?(windowId: string | null): boolean;
}

/** The real actions. */
export const REAL_ACTIONS: PrintActions = {
  print: (key, windowId) => Print.print(key, windowId),
  savePdf: (key) => Print.savePdf(key, testing.savePath ?? null),
  stoppedWaiting: (what) => Print.stoppedWaiting(what),
  sheetOps: (key) => Print.sheetOps(key),
  panelShown: (windowId) => Print.panelShown(windowId),
};

/**
 * What Print and Save as PDF run first, so nothing prints values still staged in a form session: the live sessions
 * flush and sync their previews synchronously. The form session module registers it; null where no session ever loaded.
 */
export const printFlush: { run: (() => void) | null } = { run: null };
