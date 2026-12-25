// The confirmation-copy state in My TINs' own words (buwiz-com src/account/pages/tins.rs),
// with the waiting time in the device's local date and time.
import type { TinCopyState } from "../../bir";
import { MONTHS } from "../../lib/dates";

/** `Oct 29, 2026 · 4:12 PM`, local time. */
export function copyDateTime(unix: number): string {
  const at = new Date(unix * 1000);
  const hour24 = at.getHours();
  const hour = hour24 % 12 || 12;
  const minute = String(at.getMinutes()).padStart(2, "0");
  const half = hour24 < 12 ? "AM" : "PM";
  return `${MONTHS[at.getMonth()]} ${at.getDate()}, ${at.getFullYear()} · ${hour}:${minute} ${half}`;
}

/** The copy state exactly as My TINs words it; null where the row omits copy. */
export function copySentence(copy: TinCopyState | null | undefined): string | null {
  if (!copy) return null;
  if (copy.state === "on") {
    return `Copies go to ${copy.hint}. The attached mail is the BIR's own, as it arrived.`;
  }
  if (copy.state === "waiting") {
    const effective = copyDateTime(copy.effective_at);
    if (copy.current_hint) {
      return `Copies go to ${copy.hint} from ${effective}. Until then they go to ${copy.current_hint}.`;
    }
    return `Copies go to ${copy.hint} from ${effective}. A new change before then starts the 24 hours again.`;
  }
  if (copy.state === "off") {
    return "No copy goes anywhere. Turn it on and every confirmation the BIR mails for this TIN is copied to an address of yours, with the BIR's mail attached as it arrived.";
  }
  // A state the app does not know (the account added one after this build) is
  // not worded as "off": the sentence would be wrong. The block shows nothing.
  return null;
}
