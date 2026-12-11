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
  /**
   * The preview key of the stored return the page holds now (`storedPreviewKey` of its draft), or null while it holds
   * none. Asked at every hover and click, so the page owns that preview from the moment it opens: a preview that
   * outlived the page that opened it (the same return shown again by another move) finds the page made again, with
   * no second Print.
   */
  storedKey?(): string | null;
  resolveCell(cellId: string, writerKey: string): PreviewTarget | null;
  focusTarget(target: PreviewTarget): boolean;
}

let activeBridge: PreviewFormBridge | null = null;
const previewKeys = new Map<string, Set<string>>();

/**
 * The key the Rust side gives the preview of a stored return: "draft-" and the row's id, the row being the draft's own
 * or, for an amendment not saved yet, the filed return it was copied from (bir-app-api
 * `print_preview_key_for_host_draft`: the same rule, in the same order). Null for a draft with no stored row (a Form
 * library sample): its key is random, and the page learns it only from its own Print (`noteFormPreviewKey`).
 */
export function storedPreviewKey(draft: unknown): string | null {
  const row = (value: unknown) => (typeof value === "number" && Number.isInteger(value) ? value : null);
  const held = draft && typeof draft === "object" ? (draft as { id?: unknown; screen_form_amendment?: unknown }) : null;
  const mark = held?.screen_form_amendment;
  const id = row(held?.id) ?? row(mark && typeof mark === "object" ? (mark as { id?: unknown }).id : null);
  return id === null ? null : `draft-${id}`;
}

/** The print call's privacy-safe key belongs to `formCode`'s page. The key is random or a database draft id:
 *  it carries no taxpayer identity, and the page gets it as the answer of the print call it made. */
export function noteFormPreviewKey(formCode: string, previewKey: string): void {
  const keys = previewKeys.get(formCode) ?? new Set<string>();
  keys.add(previewKey);
  previewKeys.set(formCode, keys);
}

/** The preview of `previewKey` is the page's: its stored return's, or one its own Print opened. */
function ownsPreviewKey(bridge: PreviewFormBridge, previewKey: string): boolean {
  if (previewKey === bridge.formCode || previewKey === bridge.storedKey?.()) return true;
  return previewKeys.get(bridge.formCode)?.has(previewKey) === true;
}

/** The form page registers its bridge as it opens, and clears it on dispose (the keys its prints noted go with it). */
export function registerFormBridge(bridge: PreviewFormBridge | null) {
  activeBridge = bridge;
  if (!bridge) previewKeys.clear();
}

/** What a hovered preview cell maps to on the form page, or null when the cell has no
 *  counterpart there (or no form page is open on this form). */
export function resolvePreviewCell(previewKey: string, cellId: string, writerKey: string): PreviewTarget | null {
  if (!activeBridge || !ownsPreviewKey(activeBridge, previewKey)) return null;
  return activeBridge.resolveCell(cellId, writerKey);
}

/** A click on a mapped preview cell: the form page scrolls to, highlights and focuses the
 *  target, and the main window comes forward. */
export function focusPreviewTarget(previewKey: string, target: PreviewTarget): boolean {
  if (!activeBridge || !ownsPreviewKey(activeBridge, previewKey)) return false;
  const ok = activeBridge.focusTarget(target);
  if (ok) {
    try {
      Window.get("main")?.focus();
    } catch {}
  }
  return ok;
}
