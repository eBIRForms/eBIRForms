// The one place the print preview reaches the Rust side: the `Print` module of `src/print.rs` (`ebirforms/native`).
// The preview is not a door function (it is not in `nsh/bir`): a window, a PDF and the system print panel are the
// desktop glue's, so its host (host.tsx) and its window (PreviewWindow.tsx) import `Print` from here and nowhere else.
import { Print } from "ebirforms/native";
import type { ViewRef } from "nsh";
import type { PdfProbe, PrintEvent, SheetCell, SheetDocument, SheetFormPage, SheetImage, SheetPaper, SheetRule, SheetText } from "ebirforms/native";

export { Print };
export const hasNativePreview = Print.nativePreview();
export type { PdfProbe, PrintEvent, SheetCell, SheetDocument, SheetFormPage, SheetImage, SheetPaper, SheetRule, SheetText };

/**
 * A path for Save as PDF that stands in for the save panel. Only a test sets it (a fixture); the Rust side ignores
 * it outside a test environment (EBIR_TEST_ENV), so the person is always asked in the real app.
 */
export const testing: { savePath: string | undefined } = { savePath: undefined };

/** What the window's buttons do: the real ones, or a test's. */
export interface PrintActions {
  /** Makes the PDF and shows the system print panel, owned by the window holding `anchor` (the preview's root view). */
  print(key: string, anchor: ViewRef | null): Promise<void>;
  /** Makes the PDF and saves it where the save panel says, owned like print's panel: the path, or null when cancelled. */
  savePdf(key: string, anchor: ViewRef | null): Promise<string | null>;
  /**
   * The sheets of the preview as pictures, where the app draws them itself (Windows and Linux: on the CPU, so the preview
   * needs no web view and no GPU). Absent where a web view shows the sheet's page (macOS, and a test's own actions).
   */
  sheets?(key: string): Promise<SheetImage[]>;
  /**
   * The sheets of the preview parsed for native drawing (rules, captions and field values in points, for the
   * window's canvas: the HTML->NSH spike). Every platform that has `Print.sheetDoc`; absent in a test's own actions.
   */
  sheetDoc?(key: string): Promise<SheetDocument>;
  /**
   * The preview's document as it is now: the page of a web view that starts after the preview opened (the canvases
   * drew it until a document came that they cannot draw whole). Absent in a test's own actions.
   */
  sheetPage?(key: string): string;
  /** The person pressed Cancel on a wait for `what` ("Print", "Save as PDF"): the app's log gets a line. */
  stoppedWaiting?(what: string): void;
}

/** The real actions. */
export const nativePrintDialogOpen = () => Print.nativePrintDialogOpen();

export const REAL_ACTIONS: PrintActions = {
  print: (key, anchor) => Print.print(key, anchor),
  savePdf: (key, anchor) => Print.savePdf(key, testing.savePath ?? null, anchor),
  stoppedWaiting: (what) => Print.stoppedWaiting(what),
  sheetDoc: (key) => Print.sheetDoc(key),
  sheetPage: (key) => Print.sheetPage(key),
  ...(Print.drawsSheets() ? { sheets: (key: string) => Print.sheets(key) } : {}),
};

/**
 * What Print and Save as PDF run first, so nothing prints values still staged in a form session: the live sessions
 * flush and sync their previews synchronously. The form session module registers it; null where no session ever loaded.
 */
export const printFlush: { run: (() => void) | null } = { run: null };
