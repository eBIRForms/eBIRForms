// Settings > Import / Export: the import (old runImport). The host asks for the file itself (a dialog), so the page passes no path.
import { signal } from "nsh";
import { errorText } from "../../lib/errors";
import { bir } from "../../bir";
import { ownScreens, store, toast } from "../../shell";
import { legacyDatabaseReplaced } from "./legacyState";

const busy = signal(false);
const confirming = signal(false);
const resultLine = signal<string | null>(null);

/** The outcome of the last database-archive restore, shown under the Import control (9c). */
export const importResultLine = (): string | null => resultLine();

/** Whether an import is waiting on the file dialog or the restore. */
export const importing = (): boolean => busy();

/** Whether the plain cross-account warning is open before the file picker. */
export const importConfirming = (): boolean => confirming();

/** Ask before any restore: the zip may have been made by another account. */
export function askImport(): void {
  if (!busy()) confirming.set(true);
}

/** Cancel the restore warning. */
export function cancelImport(): void {
  confirming.set(false);
}

/** The person explicitly accepted the warning; open the picker and restore. */
export async function confirmImport(): Promise<void> {
  confirming.set(false);
  await runImport();
}

type ImportResult = Record<string, unknown>;

const count = (result: ImportResult, key: string): number => Number(result[key] ?? 0);
const items = (n: number) => (n === 1 ? "item" : "items");
const plural = (n: number, one: string, many: string) => (n === 1 ? one : many);

/** One plain sentence for what an import did, every zero part left out. */
export function importSentence(input: unknown): string {
  const result = input as Record<string, unknown>;
  const restored = count(result, "restored");
  const keptNewer = count(result, "kept_newer");
  const unmatched = count(result, "unmatched") + count(result, "skipped_mid_send");
  const tie = count(result, "kept_tie");
  const further = count(result, "kept_further_along");
  const midSend = count(result, "kept_device_mid_send");
  const fileUndated = count(result, "kept_file_undated");
  const fileMidSend = count(result, "skipped_mid_send");
  const undated = count(result, "undated");
  const queuedDraft = count(result, "queued_as_draft");
  const duplicates = count(result, "duplicates_merged");
  const unreadable = Array.isArray(result.unreadable_parts) ? result.unreadable_parts.map(String) : [];
  const parts: string[] = [];
  const detailsKept = count(result, "profile_details_kept");
  const detailsFilled = count(result, "profile_details_filled");
  if (restored > 0) parts.push(`Restored ${restored} ${items(restored)} from the backup.`);
  if (detailsKept > 0 || detailsFilled > 0) {
    const detailParts: string[] = [];
    if (detailsKept > 0) detailParts.push(`${detailsKept} profile ${plural(detailsKept, "detail", "details")} on this device ${plural(detailsKept, "was", "were")} kept`);
    if (detailsFilled > 0) detailParts.push(`${detailsFilled} ${detailsKept > 0 ? "" : `profile ${plural(detailsFilled, "detail", "details")} `}${plural(detailsFilled, "was", "were")} filled from the file`);
    parts.push(`${detailParts.join("; ")}.`);
  }
  if (queuedDraft > 0)
    parts.push(`${queuedDraft} ${plural(queuedDraft, "return came", "returns came")} in as ${queuedDraft === 1 ? "a draft" : "drafts"} instead of queued.`);
  if (duplicates > 0) parts.push(`Merged ${duplicates} duplicate ${items(duplicates)} left by an older import.`);
  if (further > 0)
    parts.push(`${further} ${plural(further, "was", "were")} left as they are because this device's version is further along or newer.`);
  if (midSend > 0)
    parts.push(`${midSend} ${plural(midSend, "was", "were")} left untouched because this device is sending it.`);
  if (fileUndated > 0)
    parts.push(`${fileUndated} ${plural(fileUndated, "was", "were")} left as they are because the backup row has no readable date.`);
  if (tie > 0)
    parts.push(`${tie} ${plural(tie, "was", "were")} left as they are because the backup was not newer.`);
  const unexplainedKept = Math.max(0, keptNewer - tie - further - midSend - fileUndated);
  if (unexplainedKept > 0)
    parts.push(`${unexplainedKept} ${plural(unexplainedKept, "was", "were")} left as they are.`);
  if (fileMidSend > 0)
    parts.push(`${fileMidSend} ${plural(fileMidSend, "was", "were")} skipped because the backup copy was mid-send.`);
  if (undated > 0)
    parts.push(`${undated} ${plural(undated, "row has", "rows have")} no date, so newer cannot be proven from the backup.`);
  if (count(result, "profiles_refused") > 0) {
    parts.push("A client cannot add a tax profile. Sign in as the owner or the help desk admin.");
  }
  const unreadableCount = Math.max(0, unmatched - fileMidSend);
  if (unreadableCount > 0)
    parts.push(`${unreadableCount} couldn't be matched or read and ${unreadableCount === 1 ? "was" : "were"} skipped.`);
  if (unreadable.length > 0) parts.push(`Could not read: ${unreadable.join(", ")}.`);
  if (restored > 0) return parts.join(" ");
  if (parts.length === 0)
    return "Nothing was restored: this device already has the same or newer versions of everything in the backup.";
  return `Nothing was restored. ${parts.join(" ")}`;
}

/** Restores a taxpayer's export or a whole-database backup from a zip the person picks. The host stages and checks a
 * database backup before it replaces anything, and keeps a safety copy; every cached read is dropped afterwards.
 */
export async function runImport(): Promise<void> {
  if (busy()) return;
  busy.set(true);
  try {
    const result = await ownScreens.importArchive();
    if (result.kind === "database") {
      legacyDatabaseReplaced();
      // 9c: no confirm step, so the person reads it here — what an import means for returns already
      // sent, and the way back. There is no in-app row that imports a safety copy back, so the line
      // names the truthful route.
      // #523: the way back is in the app now — the result line and the Undo control
      // under it say so; the support route is no longer the only one.
      resultLine.set(
        "Database imported. Returns sent after this backup was made will not be in it. " +
          "A copy of what was here before is kept on this device — Undo this import puts it back."
      );
      undoable.set(true);
      toast("Database imported.", "upload");
    }
    else if (result.kind === "profile") {
      const skipped = Number(result.unmatched ?? 0) + Number(result.skipped_mid_send ?? 0);
      const icon = Number(result.restored ?? 0) === 0 && skipped > 0 ? "triangle-alert" : "upload";
      undoable.set(true);
      toast(importSentence(result), icon);
    }
    else if (result.kind === "invalid") toast("That zip has no taxpayer or database export in it.", "triangle-alert");
  } catch (error) {
    toast(`Import failed: ${errorText(error)}`, "triangle-alert");
  } finally {
    busy.set(false);
  }
}

/** Whether an import's safety copy is on this device: the Undo control's visibility. null = not yet asked this session. */
const undoable = signal<boolean | null>(null);

/** #523: whether the Undo this import control shows — the session's answer when an import or an undo ran here, the host's count otherwise. */
export function importUndoAvailable(): boolean {
  const local = undoable();
  if (local !== null) return local;
  try {
    const answer = bir.import_safety_copy_status() as { copies?: number };
    return Number(answer.copies ?? 0) > 0;
  } catch {
    return false;
  }
}

/** #523: Undo this import — the newest safety copy goes back exactly as the data was before the import; what is here now is kept as a copy first, so the undo can itself be undone. */
export function undoImport(): void {
  try {
    store.write("undo_last_import");
    const answer = bir.import_safety_copy_status() as { copies?: number };
    undoable.set(Number(answer.copies ?? 0) > 0);
    resultLine.set("The import is undone: the data from before it is back. What was here after the import is kept as a safety copy.");
    toast("Import undone.", "upload");
  } catch (error) {
    toast(`Undo failed: ${errorText(error)}`, "triangle-alert");
  }
}
