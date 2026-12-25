// Bridge between the print preview window and the form page: hovering a cell on the preview
// draws its bounding box(es), and clicking scrolls to, highlights and focuses the matching
// input on the form page when open side by side (desktop only, behind the title-bar toggle).
import { Window } from "nsh/desktop";

export interface PreviewTarget {
  /** Stable key grouping cells that light up together on hover. */
  groupId: string;
  /** "union" draws one bounding box round each place the group's cells sit in (guidePlaces: a peso+cent money join is
   *  one box; 1700's Schedule 1 row is two, its name and TIN band and its amounts in the continuation part);
   *  "multi" draws individual bounding boxes around every cell in the group simultaneously (TIN [3]-[3]-[3]-[5], multi-line address, Rule 6 specify + band, Year Ended MM/YYYY);
   *  "single" draws one box around only this cell (split option charboxes like Calendar vs Fiscal). */
  mode: "union" | "multi" | "single";
  /** Form row id ("part:item") to scroll/highlight. */
  rowId: string;
  /** Optional specific field key to focus inside the row. */
  focusKey?: string;
  /** Optional 0-based schedule row index for Schedule 1 rows. */
  scheduleRow?: number;
  /** The printed box's field is shut by another answer: rowId is that answer's row; the hint says what opens it. */
  gate?: { key: string; hint: string };
  /** A printed box no editor field shows: its guide box only shows this one-line note (rowId is ""), and a press leaves the form as it is. */
  note?: string;
}

export interface PreviewFormBridge {
  formCode: string;
  /**
   * Whether the preview of `previewKey` is this page's: the stored return's it holds now (`storedPreviewKey` of its
   * draft), or one a Print of that return opened. Asked at every hover and click, so the page owns its stored return's
   * preview from the moment it opens (one that outlived the page that opened it finds the page made again, with no
   * second Print), and stops owning a preview as soon as it shows another return.
   */
  owns?(previewKey: string): boolean;
  resolveCell(cellId: string, writerKey: string): PreviewTarget | null;
  focusTarget(target: PreviewTarget): boolean;
  /** The preview was clicked, on a box or on empty paper: it leads until the page reports a field again (guideFocus). */
  previewClicked?(): void;
  /** The field the page last focused, for the form guide's page-to-preview outline (reactive); null before any. */
  guideFocus?(): GuideFocus | null;
  /** Whether a printed cell prints the field the page last focused (every page it prints on). */
  guideCell?(cellId: string, writerKey: string): boolean;
}

/**
 * The page's focused field: its key, a count that moves at every focus, and when the filer picks the field that has the
 * keyboard again after a click on the preview (so the preview scrolls to it and outlines it again), the row
 * it is in, and whether a preview click's reveal put it there (the field that reveal focused, and no other focus).
 */
export interface GuideFocus {
  key: string;
  seq: number;
  row?: string;
  reveal?: boolean;
}

/** The form pages that have registered and not gone, oldest first. The last is the page on top: it alone answers. */
const pages: PreviewFormBridge[] = [];

/**
 * The key the Rust side gives the preview of a stored return: "draft-" and the row's id, the row being the draft's own
 * or, for an amendment not saved yet, the filed return it was copied from (bir-app-api
 * `print_preview_key_for_host_draft`: the same rule, in the same order). Null for a draft with no stored row (a Form
 * library sample): its key is random, and the page learns it only as the answer of its own Print.
 */
export function storedPreviewKey(draft: unknown): string | null {
  const row = (value: unknown) => (typeof value === "number" && Number.isInteger(value) ? value : null);
  const held = draft && typeof draft === "object" ? (draft as { id?: unknown; screen_form_amendment?: unknown }) : null;
  const mark = held?.screen_form_amendment;
  const id = row(held?.id) ?? row(mark && typeof mark === "object" ? (mark as { id?: unknown }).id : null);
  return id === null ? null : `draft-${id}`;
}

/** The preview of `previewKey` is the page's: the page says so, or the key is its bare form code (a test fixture's). */
function ownsPreviewKey(bridge: PreviewFormBridge, previewKey: string): boolean {
  return previewKey === bridge.formCode || bridge.owns?.(previewKey) === true;
}

/** The page that answers the preview of `previewKey`: the one on top, when that preview is its own. */
function pageFor(previewKey: string): PreviewFormBridge | null {
  const top = pages[pages.length - 1];
  return top && ownsPreviewKey(top, previewKey) ? top : null;
}

/**
 * The form page registers its bridge as it opens, and takes it away as it goes with the function this returns: its
 * own bridge and no other page's. While several pages stand (one opened over another, or a page made before the one
 * it replaces has gone) the newest answers; when it goes, the page beneath answers again. Which previews a page owns
 * is the page's own answer (`owns`), so nothing one page noted is ever another's.
 */
export function registerFormBridge(bridge: PreviewFormBridge): () => void {
  pages.push(bridge);
  let standing = true;
  return () => {
    if (!standing) return;
    standing = false;
    const at = pages.lastIndexOf(bridge);
    if (at >= 0) pages.splice(at, 1);
  };
}

/** What a hovered preview cell maps to on the form page, or null when the cell has no
 *  counterpart there (or the page on top is not this preview's). */
export function resolvePreviewCell(previewKey: string, cellId: string, writerKey: string): PreviewTarget | null {
  return pageFor(previewKey)?.resolveCell(cellId, writerKey) ?? null;
}

/** Any click on the preview of `previewKey`, on a box or on empty paper: the form page hears that the preview leads. */
export function notePreviewClick(previewKey: string): void {
  pageFor(previewKey)?.previewClicked?.();
}

/** A click on a mapped preview cell: the form page scrolls to, highlights and focuses the
 *  target, and the main window comes forward. */
export function focusPreviewTarget(previewKey: string, target: PreviewTarget): boolean {
  const ok = pageFor(previewKey)?.focusTarget(target) === true;
  if (ok) {
    try {
      Window.get("main")?.focus();
    } catch {}
  }
  return ok;
}

/** The field the form page focused, for the preview of `previewKey` (reactive), or null when that page is not this
 *  preview's or has focused nothing. */
export function guideFocusFor(previewKey: string): GuideFocus | null {
  return pageFor(previewKey)?.guideFocus?.() ?? null;
}

/** Whether a cell of the preview of `previewKey` prints the field its form page focused last. */
export function guidesCell(previewKey: string, cellId: string, writerKey: string): boolean {
  return pageFor(previewKey)?.guideCell?.(cellId, writerKey) === true;
}
