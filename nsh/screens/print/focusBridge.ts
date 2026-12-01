// Bridge between the print preview window and the form page: hovering a cell on the preview
// draws its bounding box(es), and clicking scrolls to, highlights and focuses the matching
// input on the form page when open side by side (desktop only, behind the title-bar toggle).
import { Window } from "nsh/desktop";

export interface PreviewTarget {
  /** Stable key grouping cells that light up together on hover. */
  groupId: string;
  /** "union" draws one bounding box around all cells in the group (Schedule 1 row, peso+cent money join);
   *  "multi" draws individual bounding boxes around every cell in the group simultaneously (TIN [3]-[3]-[3]-[5], multi-line address, Rule 6 specify + band, Year Ended MM/YYYY);
   *  "single" draws one box around only this cell (split option charboxes like Calendar vs Fiscal). */
  mode: "union" | "multi" | "single";
  /** Form row id ("part:item") to scroll/highlight. */
  rowId: string;
  /** Optional specific field key to focus inside the row. */
  focusKey?: string;
  /** Optional 0-based schedule row index for Schedule 1 rows. */
  scheduleRow?: number;
}

export interface PreviewFormBridge {
  formCode: string;
  resolveCell(cellId: string, writerKey: string): PreviewTarget | null;
  focusTarget(target: PreviewTarget): boolean;
}

let activeBridge: PreviewFormBridge | null = null;
const previewKeys = new Map<string, Set<string>>();

/** The print call's privacy-safe key belongs to `formCode`'s page. The key is random or a database draft id:
 *  it carries no taxpayer identity, and the page gets it only as the answer of the print call it made. */
export function noteFormPreviewKey(formCode: string, previewKey: string): void {
  const keys = previewKeys.get(formCode) ?? new Set<string>();
  keys.add(previewKey);
  previewKeys.set(formCode, keys);
}

function ownsPreviewKey(formCode: string, previewKey: string): boolean {
  return previewKey === formCode || previewKeys.get(formCode)?.has(previewKey) === true;
}

/** The form page registers its bridge as it opens, and clears it on dispose. */
export function registerFormBridge(bridge: PreviewFormBridge | null) {
  activeBridge = bridge;
  if (!bridge) previewKeys.clear();
}

/** What a hovered preview cell maps to on the form page, or null when the cell has no
 *  counterpart there (or no form page is open on this form). */
export function resolvePreviewCell(previewKey: string, cellId: string, writerKey: string): PreviewTarget | null {
  if (!activeBridge || !ownsPreviewKey(activeBridge.formCode, previewKey)) return null;
  return activeBridge.resolveCell(cellId, writerKey);
}

/** A click on a mapped preview cell: the form page scrolls to, highlights and focuses the
 *  target, and the main window comes forward. */
export function focusPreviewTarget(previewKey: string, target: PreviewTarget): boolean {
  if (!activeBridge || !ownsPreviewKey(activeBridge.formCode, previewKey)) return false;
  const ok = activeBridge.focusTarget(target);
  if (ok) {
    try {
      Window.get("main")?.focus();
    } catch {}
  }
  return ok;
}
