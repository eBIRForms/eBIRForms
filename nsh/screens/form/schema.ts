// Pure helpers over the form schema, ported from the old shell's form_page.js (no door, no signals).
import type { ChoiceOption, FieldType, FormSchema, SchemaField, SchemaItem, SchemaPart } from "./contract";
import { tinSegment } from "./controls/model";
import { MONTHS, shortIsoDate } from "../../lib/dates";
import { formatMoney } from "../../lib/money";
import { isDryRun } from "../../lib/statusWord";
import type { ReceiptQuestion, ScreenFormExisting, SendState } from "../../bir";
import { stripOtherError } from "./refusals";

/**
 * A listed dropdown option as { value, label }. The schema writes many as "CODE - Label" strings ("03 - March"): the
 * host takes the code, so that is the value and the whole string the label. Template text the extractor left
 * ("\" + rdo.description + \"") is dropped.
 */
export function optionOf(o: unknown): ChoiceOption | null {
  if (o && typeof o === "object") return o as ChoiceOption;
  const text = String(o);
  if (/^"/.test(text)) return null;
  const m = /^(\S+) - (.+)$/.exec(text);
  return m ? { value: m[1], label: text } : { value: text, label: text };
}

/**
 * Items whose one to five boxes are all the TIN: the 3-3-3-5 four-box shape, a three-box shape, or a single
 * whole-TIN box (PR 8). Every field must be TIN-named (tinSegment) — an item that merely mentions a TIN beside a
 * name, a count or a phone number is not a TIN row and keeps the ordinary layout. The row draws them as the TIN
 * grid — one cell per box — so the profile line and the phone proportions apply to every shape the schemas build.
 */
export function isTinItem(it: SchemaItem): boolean {
  const fs = it.f || [];
  const named = /\bTIN\b|Identification/i.test(it.l) || fs.some((x) => /\bTIN\d?\b|txtTIN/i.test(`${x.l} ${x.k}`));
  return named && fs.length >= 1 && fs.length <= 5 && fs.every(tinSegment);
}

/**
 * The phone TIN grid's column weights (PR 8): every box an equal share of the row, but the branch code 1.4 — the
 * 3-3-3-5 TIN's 1 : 1 : 1 : 1.4. The branch code is the last of four boxes: the tax profile gives it five digits on
 * every form, whatever length the form's own box names. Three boxes and a whole-TIN box get equal columns.
 */
export function tinWeights(fs: readonly SchemaField[]): number[] {
  return fs.map((f, i) => (i === fs.length - 1 && (fs.length === 4 || f.m === 5) ? 1.4 : 1));
}

/**
 * The widths in points of a TIN row's boxes at 600 pt and wider: 58 for three digits, 76 for the branch code's five
 * (the grid's 1.4 weight), and a lone whole-TIN box its own width (14 digits do not fit 58 pt).
 */
export function tinWidths(fs: readonly SchemaField[]): number[] {
  return tinWeights(fs).map((weight, i) => (weight > 1 ? 76 : fs.length === 1 ? controlWidth(fs[i], 320) : 58));
}

/** Drops hidden fields, tables whose every column is hidden, and items left with no field (unless they carry a note). */
export function withoutHidden(schema: FormSchema): FormSchema {
  const parts = schema.parts
    .map((p) => ({
      ...p,
      items: p.items
        .filter((it) => !it.rows || (it.cols || []).some((c) => c.t !== "hidden"))
        .map((it) => (it.f ? { ...it, f: it.f.filter((f) => (f.t as string) !== "hidden") } : it))
        .filter((it) => it.rows || (it.f && it.f.length) || it.note),
    }))
    .filter((p) => p.items.length);
  return { ...schema, parts };
}

/** The first part's name: "Return details" for an untitled "Page 1". */
export function partName(p: SchemaPart, i: number): string {
  return i === 0 && /^Page \d+$/.test(p.n) ? "Return details" : p.n;
}

/** The navigator's one-line name: filing instructions in parentheses go, "Schedule" becomes "Sch.". */
export function compactPartName(name: string): string {
  const short = name
    .replace(/\s*\((?:attach|if graduated|except)[^)]*\)/gi, "")
    .replace(/^Schedule\b/, "Sch.")
    .trim();
  return short || name;
}

/** A part's place in the pill and its list: tag "Part II", short "Computation of Tax". */
export function sectionNames(p: SchemaPart, i: number): { tag: string; short: string } {
  const name = partName(p, i);
  const strip = (text: string) => text.replace(/\s*\((?:attach|if graduated|except)[^)]*\)/gi, "").trim() || text;
  const at = name.indexOf(" · ");
  if (at < 0) return { tag: name === p.n ? `Section ${i + 1}` : p.n, short: strip(name) };
  return { tag: name.slice(0, at), short: strip(name.slice(at + 3)) };
}

/** The tag on a box another answer turns off, cut if it ever runs long. */
export function needsText(tag: string): string {
  const text = String(tag || "").trim();
  return text.length > 90 ? `${text.slice(0, 89).trimEnd()}…` : text;
}

/** The month, day and year boxes of an item (a printed date split in boxes): at least a month and a year. */
export interface DateParts {
  month: SchemaField;
  day: SchemaField | null;
  year: SchemaField;
}

export function dateParts(fs: SchemaField[]): DateParts | null {
  const box = (f: SchemaField) => f.t !== "radio" && f.t !== "chk";
  const find = (re: RegExp, not?: RegExp, also: (f: SchemaField) => boolean = () => true) =>
    fs.find((f) => box(f) && also(f) && re.test(`${f.l} ${String(f.k).split(":").pop()}`) && !(not && not.test(`${f.l} ${f.k}`)));
  // A box captioned for a day is the day, never the year, whatever else its caption says: 1707A's "Year end day" sits before "Year ended"
  // and was taken for the year (a picked day wrote the year into it, and the calendar opened on year 20DD).
  const namesDay = (f: SchemaField) => /\bday\b/i.test(f.l);
  const month = find(/month|\bmm\b/i, /months|no\.? of/i);
  const year = find(/year|yyyy|\byr\b/i, /month|years ended|no\.? of/i, (f) => !namesDay(f));
  const day = fs.find((f) => box(f) && namesDay(f) && !/days|month/i.test(`${f.l} ${f.k}`)) ?? find(/\bday\b|\bdd\b|[a-z]day\b|day\d*$/i, /days|month|year/i);
  if (!month || !year || month === year) return null;
  return { month, day: day && day !== month && day !== year ? day : null, year };
}

/** An item the host marks one_date: its month, day and year boxes are one date box, keyed "<month key>#date". */
export interface OneDate extends DateParts {
  oneKey: string;
}

export function oneDates(it: SchemaItem): OneDate[] {
  const fields = it.f || [];
  return (it.one_dates || []).flatMap(([m, d, y]) => {
    const month = fields.find((field) => field.k === m);
    const day = fields.find((field) => field.k === d);
    const year = fields.find((field) => field.k === y);
    return month && day && year ? [{ month, day, year, oneKey: `${month.k}#date` }] : [];
  });
}

export function oneDate(it: SchemaItem): OneDate | null {
  return oneDates(it)[0] || null;
}

/** An item the host marks one_periods: its month and year boxes are one MM/YYYY field, keyed "<month key>#period". */
export interface OnePeriod {
  month: SchemaField;
  year: SchemaField;
  periodKey: string;
  /** The host's registry says the year box stores two digits (20YY or a two-digit select). */
  twoDigit: boolean;
}

export function onePeriods(it: SchemaItem): OnePeriod[] {
  const fields = it.f || [];
  const twoDigit = new Set(it.one_period_two_digit || []);
  return (it.one_periods || []).flatMap(([m, y]) => {
    const month = fields.find((field) => field.k === m);
    const year = fields.find((field) => field.k === y);
    return month && year ? [{ month, year, periodKey: `${month.k}#period`, twoDigit: twoDigit.has(y) }] : [];
  });
}

/** One end of a date_ranges pair: a one-date's triple (1600WP) or a single date/text box. */
export interface RangeEnd {
  /** The key the range mark names (a one-date's month key, or the box's own). */
  anchor: string;
  /** A one-date end, or null for a whole-date box. */
  date: OneDate | null;
  /** The single box of a whole-date end. */
  field: SchemaField | null;
  /** The key edits go through ("<month key>#date" for a triple, the box's key else). */
  editKey: string;
}

export interface DateRange {
  from: RangeEnd;
  to: RangeEnd;
  derived: boolean;
}

export function dateRanges(it: SchemaItem): DateRange[] {
  const fields = it.f || [];
  const dates = oneDates(it);
  const end = (anchor: string): RangeEnd | null => {
    const date = dates.find((d) => d.month.k === anchor);
    if (date) return { anchor, date, field: null, editKey: date.oneKey };
    const field = fields.find((f) => f.k === anchor);
    return field ? { anchor, date: null, field, editKey: anchor } : null;
  };
  return (it.date_ranges || []).flatMap(([f, t]) => {
    const from = end(f);
    const to = end(t);
    return from && to ? [{ from, to, derived: (it.derived_to ?? []).includes(t) }] : [];
  });
}

/** BIR's own words for the income-tax ATCs the forms list as bare codes. */
const ATC_TITLES: Record<string, string> = {
  II011: "Compensation Income",
  II012: "Business Income – Graduated IT Rates",
  II013: "Mixed Income – Graduated IT Rates",
  II014: "Income from Profession – Graduated IT Rates",
  II015: "Business Income – 8% IT Rate",
  II016: "Mixed Income – 8% IT Rate",
  II017: "Income from Profession – 8% IT Rate",
};

/** A radio's label as the page shows it ("Fiscal start month: 1" shows "1"; "ATC II012" its title). */
export function choiceLabel(f: SchemaField): string {
  const text = f.l.replace(/^.*?:\s*/, "");
  const code = /^A?TC\s+([A-Z]{2}\d{3})$/.exec(text)?.[1];
  return code ? (ATC_TITLES[code] ? `${code}  ${ATC_TITLES[code]}` : code) : text;
}

/** The width a box gets (old controlWidth). */
export function controlWidth(f: { t: FieldType | "hidden"; m?: number }, available: number): number {
  if (f.t === "money" || f.t === "num") return Math.min(230, available);
  if (f.t === "pct") return 88;
  // "September 30, 1988" is the widest long date: 126 pt of text plus the box's padding, gap and
  // calendar button needs about 174, so the smallest multiple of 4 that holds it is 176 (B14).
  if (f.t === "date") return 176;
  if (f.t === "int") return f.m && f.m <= 4 ? 88 : 140;
  if (f.t === "sel") return Math.min(260, available);
  if (f.t === "text" && f.m && f.m <= 4) return 88;
  return Math.min(320, available);
}

/**
 * How a read-only return says it was sent: the worker's dry run ("Test send: not filed. Nothing reached the BIR."), the local mock relay
 * (`viaRelay`: the door sends through it, docs/relay.md) or a real send ("Sent to BIR Nov 18, 2026").
 */
export function sentWords(submittedAt: string, dryRun: boolean, viaRelay = false): string {
  const when = shortIsoDate(submittedAt);
  if (dryRun) return "Test send: not filed. Nothing reached the BIR.";
  return viaRelay ? `Sent to the mock relay ${when}, not to BIR` : `Sent to BIR ${when}`;
}

/** An RFC 3339 time (the host's `next_try_at`, fractions and an offset allowed) as a Date; null when it does not read as one. */
export function rfc3339(text: string): Date | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2})(?::(\d{2})(?:\.\d+)?)?(Z|[+-]\d{2}:?\d{2})?$/i.exec(text.trim());
  if (!m) return null;
  const utc = Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], m[6] ? +m[6] : 0);
  const zone = m[7] && m[7].toUpperCase() !== "Z" ? /^([+-])(\d{2}):?(\d{2})$/.exec(m[7]) : null;
  const offset = zone ? (zone[1] === "-" ? -1 : 1) * (Number(zone[2]) * 60 + Number(zone[3])) : 0;
  const at = new Date(utc - offset * 60_000);
  return Number.isNaN(at.getTime()) ? null : at;
}

/** "3:40 PM" on today's date (local time), "on Nov 25 at 3:40 PM" on another day this year, "on Jan 2, 2027 at 3:40 PM" in another year. */
export function tryTime(at: Date, now: Date): string {
  const hours = at.getHours();
  const time = `${hours % 12 || 12}:${String(at.getMinutes()).padStart(2, "0")} ${hours < 12 ? "AM" : "PM"}`;
  const sameDay = at.getFullYear() === now.getFullYear() && at.getMonth() === now.getMonth() && at.getDate() === now.getDate();
  if (sameDay) return `at ${time}`;
  const day = `${MONTHS[at.getMonth()]} ${at.getDate()}${at.getFullYear() === now.getFullYear() ? "" : `, ${at.getFullYear()}`}`;
  return `on ${day} at ${time}`;
}

/** The question about a BIR confirmation two Submitted returns share by file name: its line, and each return by what differs. */
export function receiptQuestionWords(question: ReceiptQuestion, now: Date): { text: string; choices: { id: number; label: string; says: string }[] } {
  return {
    text: `Its confirmation is of ${question.received}, and ${question.returns.length === 2 ? "both" : `${question.returns.length}`} returns have that file name. If you do not know, they stay Submitted.`,
    choices: question.returns.map((one, i) => {
      const sent = one.submitted_at ? rfc3339(one.submitted_at) : null;
      const says = [
        one.party,
        one.amount == null ? null : `₱${formatMoney(String(one.amount))}`,
        sent && `sent ${tryTime(sent, now)}`,
      ];
      return { id: one.draft_id, label: i === 0 ? "This return" : question.returns.length > 2 ? "Another return" : "The other return", says: says.filter(Boolean).join(" · ") };
    }),
  };
}

/** A sentence that ends in a full stop (or its own ! or ?). */
const stopped = (text: string): string => (/[.!?]$/.test(text.trim()) ? text.trim() : `${text.trim()}.`);

/**
 * What the page says about the return's send (the host's `send`): its line, and for a held send or one waiting for its next try, when
 * it goes again in local time ("It goes again at 3:40 PM." / "Next try at 3:40 PM."; the date too when it is not today).
 */
export function sendWords(send: SendState, now: Date): string {
  const at = send.next_try_at ? rfc3339(send.next_try_at) : null;
  if (!at || (send.stage !== "held" && send.stage !== "waiting")) return send.line;
  // A sign-in hold is not a timed retry: the worker is paused until the person signs in, so its own sentence is
  // the whole truth whether the stored time is ahead or already past.
  const signInHold = send.stage === "held" && (send.line.startsWith("Sign in to send returns") || send.line.startsWith("The saved Buwiz sign-in is for another server"));
  if (signInHold) return stopped(send.line);
  if (at <= now) return `${stopped(send.line)} Trying again now.`;
  return `${stopped(send.line)} ${send.stage === "held" ? "It goes again" : "Next try"} ${tryTime(at, now)}.`;
}

/** The codes of a refusal the person fixes on their Buwiz account. */
export const ACCOUNT_FIX_CODES: readonly string[] = ["tin_not_active", "tin_unverified", "tin_needs_fix"];

/** Said under a refusal the person fixes on their Buwiz account (plain text, no link). */
export const ACCOUNT_FIX = "Open your Buwiz account to fix this: https://account.buwiz.com";

/** The confirm step of each answer to a send whose outcome is unknown: the question, and its button. */
export const RESOLVE_ASK = {
  received: { question: "Mark this return as sent to the BIR?", button: "Mark as sent" },
  not_received: { question: "Put this return back to Draft so you can send it again?", button: "Back to Draft" },
} as const;

/** The strip on an amended return's filed version, opened from its history. */
export function filedOriginalStrip(view: { filed_on: string | null }): string {
  const when = view.filed_on ? ` on ${shortIsoDate(view.filed_on)}` : "";
  return `This is the version filed${when}, kept in this return's history; the current return is its amendment. Nothing here can be changed.`;
}

/** Where an amended return's filed version goes. */
export const FILED_KEPT = "The filed version is kept in this return's history.";

/** A filed return whose tax profile changed after it. */
export const PROFILE_CHANGED_NOTE = "The tax profile changed after this return was filed. This return keeps what was filed.";
/** The same note on a dry run, which was never filed (only simulated). */
export const PROFILE_CHANGED_DRY_RUN_NOTE = "The tax profile changed after this test send. This return keeps what the test send held.";

/** The note above a read-only return's profile changes: a filed return's, or a dry run's (`dryRun`). */
export function profileChangedNote(dryRun: boolean): string {
  return dryRun ? PROFILE_CHANGED_DRY_RUN_NOTE : PROFILE_CHANGED_NOTE;
}

/** `said` with one more sentence after it, parted by a stop where `said` ends without one. */
export function addSentence(said: string | undefined, sentence: string): string {
  const before = (said ?? "").trimEnd();
  if (!before) return sentence;
  return `${before}${/[.!?…]$/.test(before) ? "" : "."} ${sentence}`;
}

export function profileUpdatesNote(updates: string[]): string {
  return `Updated from your tax profile: ${updates.join("; ")}`;
}

export function profileDiffersNote(differs: string[]): string {
  return `Differs from your profile: ${differs.join("; ")}`;
}

/** The note at the top of a Form library sample (Save is explicit until its period is set; then it autosaves). */
export const SAMPLE_NOTE =
  "A sample from the Form library. Set its period and it becomes your return for that period, saved as you type; if that period already has a return, you choose what to do with it. Save as return asks for the period. New return (the + button or Cmd/Ctrl+N) starts a blank one.";

/** The same note on a form New return opened that asks for its own period. */
export const NEW_RETURN_NOTE = "Set this return's period and it is saved as you type. If that period already has a return, you choose what to do with it.";

/** A sample's period parts in the period dialog, labelled. */
export const PERIOD_PART_LABELS: Record<string, string> = {
  year: "Year (YYYY)",
  month: "Month (MM)",
  year_end_month: "Year-end month (MM)",
  day: "Day (DD)",
  date: "Date (MM/DD/YYYY)",
  quarter: "Quarter",
};

export interface OfferChoice {
  id: "load" | "view" | "amend" | "another" | "keep";
  label: string;
  hint: string;
  variant: "primary" | "secondary" | "danger";
}

/** What the existing-return offer says and offers for a stored return's status. */
export function existingOfferFor(existing: ScreenFormExisting): { title: string; subtitle: string; choices: OfferChoice[]; fastLane: boolean } {
  const label = existing.label;
  const has = (action: string) => (existing.actions || []).includes(action as never);
  const keep: OfferChoice = { id: "keep", label: "Keep this form", hint: "Stay in the sample; the period clears.", variant: "secondary" };
  const stay: OfferChoice[] = has("another")
    ? [{ id: "another", label: "Start another for this day", hint: "For another sale. What you typed stays.", variant: "secondary" }, keep]
    : [keep];
  if (existing.status === "Draft") {
    return {
      title: `You already have a ${label} draft`,
      subtitle: existing.updated_at ? `edited ${shortIsoDate(existing.updated_at)}.` : "",
      choices: [{ id: "load", label: "Load saved draft", hint: "Continue where you left off.", variant: "primary" }, ...stay],
      fastLane: !has("another"),
    };
  }
  if (existing.status === "Queued") {
    return {
      title: `${label} is queued to send to BIR`,
      subtitle: "",
      choices: [{ id: "view", label: "View it", hint: "Read-only while it waits to send.", variant: "primary" }, ...stay],
      fastLane: false,
    };
  }
  // A send the worker only simulated is no submission: it says "dry run", the form page's word (`statusWord`).
  const dry = isDryRun(existing);
  const filed = existing.status === "Submitted" ? "submitted" : "filed";
  const hint = dry ? "See exactly what was in the test send." : `See exactly what was ${filed}.`;
  const choices: OfferChoice[] = [{ id: "view", label: "View read-only", hint, variant: "primary" }];
  if (has("amend")) choices.push({ id: "amend", label: "Amend this return", hint: `New amended return. ${FILED_KEPT}`, variant: "danger" });
  choices.push(...stay);
  return { title: dry ? `Test send: not filed. Nothing reached the BIR.` : `${label} was ${filed}`, subtitle: "", choices, fastLane: false };
}

/** A host refusal in plain words: bir-core's "Other error: " prefix is not for the filer. */
export function plainRefusal(text: string): string {
  return stripOtherError(text);
}

/**
 * How many items a host refusal lists: bir-core writes a refused Queue as "field: message; field: message", with the host's own names for
 * the boxes ("taxes_withheld", "tin"). 0 for any other sentence, which is said as it is.
 */
export function listedFields(text: string): number {
  const entry = /^[a-z][a-z0-9_.]*: \S/;
  const parts = String(text).split(/;\s+(?=[a-z][a-z0-9_.]*: )/);
  return parts.every((p) => entry.test(p)) ? parts.length : 0;
}

/**
 * The host's page notices (screen_form_module.rs `evaluate_here`) are listed beside the validation messages but are not validation: a Queue is
 * never refused for one. They sit on these fields (a stored 2553 row's ATC, a 1604E legacy total's penalties, 1606's sale date, 1701's imported
 * spouse RDO, 1702EX's attached rows, 1702RT's MCIT, "one_date": a partial date on an as-needed form).
 */
const PAGE_NOTICES: Record<string, RegExp> = {
  "1604E": /^schedule\d+\[\d+\]\.penalties$/,
  "1606": /^transaction_date$/,
  "1701": /^spouse_rdo_code$/,
  "1702EX": /^(other_credits|other_deductions|special_rows)\.\d+$/,
  "1702RT": /^schedule_4\.rows\[\d+\]\.mcit$/,
  "2553": /^schedule\[\d+\]\.atc_code$/,
};

/** Whether the message the host put on `field` of form `form` is a page notice (never a reason for a refused Queue). */
export function isPageNotice(form: string, field: string): boolean {
  return field === "one_date" || Boolean(PAGE_NOTICES[form]?.test(field));
}

/** Every key an item binds (a schedule's every cell, a pooled line's pool). */
export function keysOf(it: SchemaItem): string[] {
  if (it.rows) return (it.keys ?? []).flat();
  return (it.f ?? []).flatMap((f) => (f.pool ? f.pool.keys : [f.k]));
}

/** An empty schedule cell, as the host reads a row (bir-core's row is_blank): blank text, a zero amount, an unticked box. */
export function emptyCell(value: string, type: string): boolean {
  const v = String(value ?? "").trim();
  if (v === "") return true;
  if (type === "money" || type === "num" || type === "pct" || type === "int") return /^[-+]?0*\.?0*$/.test(v.replace(/[,₱%\s]/g, ""));
  if (type === "chk" || type === "radio") return !(v === "true" || v === "1" || v === "Y");
  return false;
}

/** An item's radios as the host's one-answer groups: the same `grp` together, in the order they first appear; radios the
 *  host left ungrouped form the item's own group (the period's Quarter picks, a lone choice). */
export function radioGroups(radios: SchemaField[]): SchemaField[][] {
  const order: string[] = [];
  const byKey = new Map<string, SchemaField[]>();
  for (const f of radios) {
    const key = f.grp || "";
    if (!byKey.has(key)) {
      byKey.set(key, []);
      order.push(key);
    }
    (byKey.get(key) as SchemaField[]).push(f);
  }
  return order.map((key) => byKey.get(key) as SchemaField[]);
}

/**
 * The control a preview click on the tick box `key` names, when the item draws several tick boxes of that kind (the
 * split options the sheet prints as one box each: Calendar and Fiscal, a row of checkboxes). A radio's control is its
 * one-answer group ("radio:<rowId>", a further group of a multi-group item "radio:<rowId>-g<i>", as rows.tsx registers
 * them); a checkbox is a box of its own, by its own key. Null for any other key: no split option.
 */
export function splitOptionKey(it: SchemaItem, rowId: string, key: string): string | null {
  const fs = it.f || [];
  const field = fs.find((f) => f.k === key);
  if (!field || (field.t !== "radio" && field.t !== "chk")) return null;
  if (fs.filter((f) => f.t === field.t).length < 2) return null;
  if (field.t === "chk") return key;
  const groups = radioGroups(fs.filter((f) => f.t === "radio"));
  const gi = groups.findIndex((g) => g.some((f) => f.k === key));
  return `radio:${groups.length > 1 && gi > 0 ? `${rowId}-g${gi}` : rowId}`;
}

/** One visual control a row draws (rows.tsx's layout): a box, a radio group, a period, a date, a range, the TIN grid. */
export interface ControlGroup {
  /** The keys a preview-click pulse can name for this control: a box's own key, a radio group's focus key
   *  ("radio:<rowId>", further groups of a multi-group item "radio:<rowId>-g<i>"), a period's month, year or
   *  "<month>#period" key, a one-date's parts or its "<month>#date" key, a range's anchors and date parts. */
  keys: string[];
  /** The schema box keys the control draws: it is on the page unless every one is gated away (G1 hiddenBoxes). */
  members: string[];
}

/**
 * The visual controls of an item's row, mirroring the layout rows.tsx's Controls draws, in layout order. The
 * preview-click highlight uses it to tell a row that effectively IS one control (the TIN grid, a lone period
 * field: it pulses as a whole row) from a row of several fields (2551Q item 9's address and ZIP, item 12's
 * radio group and its specify box: the pulse names one control). A schedule item has none (its rows pulse
 * per row). Static per schema: a control another answer keeps shut is still listed — drawn-ness is the
 * members' caller-side check, live against the row's hiddenBoxes.
 */
export function controlGroups(it: SchemaItem, rowId: string): ControlGroup[] {
  if (it.rows) return [];
  const fs = it.f || [];
  if (!fs.length) return [];
  if (isTinItem(it)) return [{ keys: fs.map((f) => f.k), members: fs.map((f) => f.k) }];
  const dates = oneDates(it);
  const periods = onePeriods(it);
  const ranges = dateRanges(it);
  // The keys a period or a range draws itself, as rows.tsx groups them: its boxes never render on their own.
  const grouped = new Set<string>([
    ...periods.flatMap((p) => [p.month.k, p.year.k]),
    ...ranges.flatMap((r) => [
      r.from.anchor, r.to.anchor,
      ...(r.from.date ? [r.from.date.month.k, r.from.date.day?.k, r.from.date.year.k] : []),
      ...(r.to.date ? [r.to.date.month.k, r.to.date.day?.k, r.to.date.year.k] : []),
    ]),
  ] as string[]);
  const radios = fs.filter((f) => f.t === "radio");
  const boxes = fs.filter((f) => f.t !== "radio");
  const groups = radioGroups(radios);
  // An "Others (Specify)" box — the item's one plain box beside an Others choice — sits full width under the group.
  const othersPick = radios.some((f) => /others|specify/i.test(choiceLabel(f)));
  const standalone = boxes.filter(
    (f) => !grouped.has(f.k) && !dates.some((d) => [d.month.k, d.day?.k, d.year.k].includes(f.k)) && f.t !== "chk" && f.t !== "date",
  );
  const depBox = othersPick && standalone.length === 1 && (standalone[0].t === "text" || standalone[0].t === "int") ? standalone[0] : null;
  const out: ControlGroup[] = [];
  groups.forEach((g, i) => {
    // The first group keeps the row's own focus key ("radio:<rowId>"); further groups take the "-g<i>" suffix,
    // as rows.tsx names them for registerFocus.
    const gid = groups.length > 1 && i > 0 ? `${rowId}-g${i}` : rowId;
    out.push({ keys: [`radio:${gid}`], members: g.map((f) => f.k) });
  });
  if (depBox) out.push({ keys: [depBox.k], members: [depBox.k] });
  for (const p of periods) {
    out.push({ keys: [p.month.k, p.year.k, p.periodKey], members: [p.month.k, p.year.k] });
  }
  for (const r of ranges) {
    const endKeys = (e: DateRange["from"]): string[] =>
      e.date ? [e.date.month.k, e.date.day?.k, e.date.year.k].filter((k): k is string => Boolean(k)) : [e.anchor];
    const members = [...endKeys(r.from), ...endKeys(r.to)];
    // A click can name any of the range's keys, the one-date parts of a triple end or its "<month>#date" edit key.
    const keys = [...new Set([...members, r.from.editKey, r.to.editKey])];
    out.push({ keys, members });
  }
  for (const f of boxes) {
    if (depBox !== null && f.k === depBox.k) continue;
    if (grouped.has(f.k)) continue;
    const date = dates.find((candidate) => [candidate.month.k, candidate.day?.k, candidate.year.k].includes(f.k));
    if (date && date.month.k !== f.k) continue;
    if (date) {
      const members = [date.month.k, date.day?.k, date.year.k].filter((k): k is string => Boolean(k));
      out.push({ keys: [...members, date.oneKey], members });
      continue;
    }
    out.push({ keys: [f.k], members: [f.k] });
  }
  return out;
}
