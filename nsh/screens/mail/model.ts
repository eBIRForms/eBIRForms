// Mail's words and lists, with no signal and no host in them: what a letter is called, whose it is, its day, which letters show, the
// boxes and their order. The computer look (Wide.tsx) and the phone look (Cards.tsx) say what this file says. Every day and time is
// Philippine time, whatever the device's own zone.
import type { MailLetter, MailLetterText, MailPeriod, MailState, MailWaiting, ReturnRow, Taxpayer, TinStatusRow } from "../../bir";
import { MONTHS, MONTHS_LONG } from "../../lib/dates";

// ---------------------------------------------------------------- days and times

/** The Philippines are eight hours ahead of UTC all year. */
const MANILA = 8 * 3600;
const DAY = 24 * 3600;

interface Moment {
  year: number;
  month: number;
  day: number;
  hour: number;
  minute: number;
}

function manila(unix: number): Moment {
  const at = new Date((unix + MANILA) * 1000);
  return { year: at.getUTCFullYear(), month: at.getUTCMonth() + 1, day: at.getUTCDate(), hour: at.getUTCHours(), minute: at.getUTCMinutes() };
}

/** The Philippine day a moment is on, counted from 1970: one number, one day. */
export function dayNumber(unix: number): number {
  return Math.floor((unix + MANILA) / DAY);
}

const seconds = (now: Date): number => Math.floor(now.getTime() / 1000);

function dayWords(unix: number, now: Date, months: readonly string[]): string {
  const at = manila(unix);
  const day = `${months[at.month - 1]} ${at.day}`;
  return at.year === manila(seconds(now)).year ? day : `${day}, ${at.year}`;
}

/** "Dec 10"; another year's day carries its year: "Dec 10, 2025". */
export function shortDay(unix: number, now: Date): string {
  return dayWords(unix, now, MONTHS);
}

/** "2:14 PM". */
export function clockTime(unix: number): string {
  const at = manila(unix);
  return `${at.hour % 12 || 12}:${String(at.minute).padStart(2, "0")} ${at.hour < 12 ? "AM" : "PM"}`;
}

/** "Dec 10, 2026, 2:14 PM": the letter's own line, always with the year. */
export function fullTime(unix: number): string {
  const at = manila(unix);
  return `${MONTHS[at.month - 1]} ${at.day}, ${at.year}, ${clockTime(unix)}`;
}

/** "Today" or "Yesterday", or null for any other day. */
function nearDay(unix: number, now: Date): "Today" | "Yesterday" | null {
  const back = dayNumber(seconds(now)) - dayNumber(unix);
  return back === 0 ? "Today" : back === 1 ? "Yesterday" : null;
}

/** The heading over a day's letters on the phone: "Today", "Yesterday", "December 10", "December 10, 2025". */
export function dayHeading(unix: number, now: Date): string {
  return nearDay(unix, now) ?? dayWords(unix, now, MONTHS_LONG);
}

/** "Today, 9:00 AM" or "Dec 10, 2:14 PM": the phone's letter. */
export function nearTime(unix: number, now: Date): string {
  return `${nearDay(unix, now) ?? shortDay(unix, now)}, ${clockTime(unix)}`;
}

/** "Sent today", "Sent yesterday", "Sent Dec 10"; a return that does not say when: "Sent". */
export function sentDay(unix: number | null, now: Date): string {
  if (unix === null) return "Sent";
  return `Sent ${nearDay(unix, now)?.toLowerCase() ?? shortDay(unix, now)}`;
}

// ---------------------------------------------------------------- periods

const QUARTERS = ["1st", "2nd", "3rd", "4th"];

function periodWords(p: MailPeriod | null, months: readonly string[], long: boolean): string | null {
  if (p === null) return null;
  const month = p.month === null ? undefined : months[p.month - 1];
  switch (p.kind) {
    case "month":
      return month ? `${month} ${p.year}` : null;
    case "quarter": {
      const nth = p.quarter === null ? undefined : QUARTERS[p.quarter - 1];
      return nth ? (long ? `${nth} quarter ${p.year}` : `Q${p.quarter} ${p.year}`) : null;
    }
    case "day":
      return month && p.day !== null ? `${month} ${p.day}, ${p.year}` : null;
    case "year":
      return String(p.year);
    default:
      return null;
  }
}

/** "Nov 2026", "Q3 2026", "2025", "Jun 15, 2026"; null when the letter does not say its period. */
export function periodShort(p: MailPeriod | null): string | null {
  return periodWords(p, MONTHS, false);
}

/** "November 2026", "3rd quarter 2026", "2025", "June 15, 2026". */
export function periodLong(p: MailPeriod | null): string | null {
  return periodWords(p, MONTHS_LONG, true);
}

// ---------------------------------------------------------------- boxes

const digitsOf = (tin: string): string => tin.replace(/\D/g, "");
/** The nine digits of a TIN, however it is written. */
export const rootOf = (tin: string): string => digitsOf(tin).slice(0, 9);
/** The five digits of a TIN's branch: "00000" for a TIN written without one. */
export const branchOf = (tin: string): string => digitsOf(tin).slice(9).padStart(5, "0");
const dashed = (root: string): string => `${root.slice(0, 3)}-${root.slice(3, 6)}-${root.slice(6, 9)}`;

export const HEAD_OFFICE = "00000";

export interface BoxBranch {
  code: string;
  name: string;
}

/** Why a TIN has no box yet, and what the person can do about it. */
export interface BoxLock {
  line: string;
  action: "verify" | "fix" | null;
  /** The branch the action is for. */
  branch: string;
  /** The account site's page for it, for a TIN that has no tax profile on this device. */
  url: string | null;
}

/** One TIN of Mail: its box, or the lock that stands in its place. */
export interface Box {
  root: string;
  /** 000-123-453 */
  tin: string;
  name: string;
  /** Null while the TIN has no box. */
  address: string | null;
  branches: BoxBranch[];
  lock: BoxLock | null;
}

/** What a branch is called: the device's own name for it first, then the account's. */
function branchName(code: string, taxpayer: Taxpayer | undefined, label: string | undefined): string {
  if (code === HEAD_OFFICE) return "Head office";
  const head = taxpayer?.branches.find((b) => b.is_head_office)?.name;
  const own = taxpayer?.branches.find((b) => b.code === code)?.name.trim();
  if (own && own !== taxpayer?.name && own !== head) return own;
  return label?.trim() || `Branch ${code}`;
}

/** The TINs that wait for their box: the account's own rows that are not verified. A shared TIN, a test TIN and one another account holds are none. */
function lockOf(rows: TinStatusRow[]): BoxLock | null {
  if (rows.some((r) => r.shared || r.test_only || r.owned_elsewhere || r.share !== "none")) return null;
  if (rows.some((r) => r.server_status === "approved" || r.server_status === "paused")) return null;
  const row = rows.find((r) => r.branch === HEAD_OFFICE) ?? rows[0];
  const at = { branch: row.branch, url: row.action_url };
  const drawn = "It opens when this TIN is verified.";
  if (row.server_status === null || row.server_status === "unverified") return { ...at, line: drawn, action: "verify" };
  return { ...at, line: row.message?.trim() || drawn, action: row.server_status === "needs_fix" ? "fix" : null };
}

/**
 * Every TIN Mail shows: the boxes in the account's order, then the TINs that wait for theirs. `rows` is the account's list of TINs; without
 * it (offline from the start) nobody knows which TIN is not verified and which one is only shared, so none is called locked.
 */
export function boxesOf(state: MailState, taxpayers: readonly Taxpayer[], rows: readonly TinStatusRow[]): Box[] {
  const local = new Map(taxpayers.map((t) => [t.tin_root, t]));
  const boxes: Box[] = state.boxes.map((b) => {
    const root = rootOf(b.tin);
    const own = local.get(root);
    return {
      root,
      tin: dashed(root),
      name: own?.name ?? (b.name.trim() || dashed(root)),
      address: b.address,
      branches: b.branches.map((x) => ({ code: x.code, name: branchName(x.code, own, x.label) })),
      lock: null,
    };
  });
  const open = new Set(boxes.map((b) => b.root));
  const waiting = new Map<string, TinStatusRow[]>();
  for (const row of rows) {
    if (open.has(row.tin_root)) continue;
    const list = waiting.get(row.tin_root);
    if (list) list.push(row);
    else waiting.set(row.tin_root, [row]);
  }
  for (const [root, list] of waiting) {
    const lock = lockOf(list);
    if (lock) boxes.push({ root, tin: dashed(root), name: local.get(root)?.name ?? dashed(root), address: null, branches: [], lock });
  }
  return boxes;
}

/** The cards' order: TINs with new letters, TINs without, TINs without a box; inside each the account's own order. */
export function newFirst(boxes: readonly Box[], fresh: ReadonlyMap<string, number>): string[] {
  const rank = (b: Box): number => (b.lock ? 2 : (fresh.get(b.root) ?? 0) > 0 ? 0 : 1);
  return [0, 1, 2].flatMap((r) => boxes.filter((b) => rank(b) === r).map((b) => b.root));
}

/** "3 mail boxes": the TINs that have one. */
export function boxCount(boxes: readonly Box[]): string {
  const n = boxes.filter((b) => !b.lock).length;
  return `${n} mail ${n === 1 ? "box" : "boxes"}`;
}

/** What an empty Mail says to a person none of whose TINs has a box: a firm hears how its clients can let it read. */
export function noBoxLine(rows: readonly TinStatusRow[]): string {
  return rows.some((r) => r.shared)
    ? "Your clients can let you read their mail. They switch it on at account.buwiz.com, under My TINs."
    : "It opens when a TIN is verified.";
}

// ---------------------------------------------------------------- letters

/** One letter as the lists read it. */
export interface Row {
  id: string;
  letter: MailLetter;
  root: string;
  branch: string;
  /** The moment it is listed under: when the BIR got the return, else when the letter came in. */
  at: number;
  /** "1601C" and "Nov 2026 · amended", or null when the letter says less. */
  form: string | null;
  period: string | null;
  /** The two in one, or "A letter from the BIR", "A test letter". */
  title: string;
  name: string;
  branchName: string;
  /** What the phone's search looks through, and the computer's (the taxpayer alone). */
  find: string;
  findOwner: string;
}

/** A sent return that has no letter yet. */
export interface WaitingRow {
  key: string;
  root: string;
  branch: string;
  form: string;
  /** "Nov 2026 · amended", or "". */
  period: string;
  name: string;
  branchName: string;
  sent: number | null;
  find: string;
  findOwner: string;
}

const AMENDED = " · amended";

/** True when the BIR's own receipt lines are in the letter: the form, its period and the time the BIR got it. Only then does Mail say that the BIR has the return. */
export function confirms(letter: MailLetter): boolean {
  return !letter.test && letter.form !== null && periodShort(letter.period) !== null && letter.bir_received_at !== null;
}

/** The form and period a list may name a letter by, or null. */
function namedBy(letter: MailLetter): { form: string; period: string } | null {
  const period = periodShort(letter.period);
  if (letter.form === null || period === null || !(letter.test || confirms(letter))) return null;
  return { form: letter.form, period: letter.amended ? period + AMENDED : period };
}

const ownerOf = (boxes: readonly Box[], root: string, code: string): { name: string; branchName: string } => {
  const box = boxes.find((b) => b.root === root);
  return { name: box?.name ?? dashed(root), branchName: box?.branches.find((b) => b.code === code)?.name ?? branchName(code, undefined, undefined) };
};

/** Lower-case words a search looks through, a TIN with and without its dashes. */
const findable = (name: string, tin: string, ...more: (string | null)[]): string =>
  [name, tin, digitsOf(tin), ...more].filter(Boolean).join(" ").toLowerCase();

/** The letters as rows, the newest first, also inside one day. */
export function rowsOf(letters: readonly MailLetter[], boxes: readonly Box[]): Row[] {
  return letters
    .map((letter): Row => {
      const root = rootOf(letter.tin);
      const branch = branchOf(letter.tin);
      const owner = ownerOf(boxes, root, branch);
      const named = namedBy(letter);
      const tin = `${dashed(root)}-${branch}`;
      return {
        id: letter.id,
        letter,
        root,
        branch,
        at: letter.bir_received_at ?? letter.received_at,
        form: named?.form ?? null,
        period: named?.period ?? null,
        title: named ? `${named.form} ${named.period}` : letter.test ? "A test letter" : "A letter from the BIR",
        ...owner,
        find: findable(owner.name, tin, owner.branchName, letter.form, letter.form_name, periodShort(letter.period), periodLong(letter.period)),
        findOwner: findable(owner.name, tin),
      };
    })
    .sort((a, b) => b.at - a.at || b.letter.received_at - a.letter.received_at || (a.id < b.id ? 1 : -1));
}

/** The sent returns without a letter as rows, the last sent first. */
export function waitingOf(list: readonly MailWaiting[], boxes: readonly Box[]): WaitingRow[] {
  return list
    .map((w, i): WaitingRow => {
      const root = rootOf(w.tin);
      const branch = branchOf(w.tin);
      const owner = ownerOf(boxes, root, branch);
      const period = periodShort(w.period) ?? "";
      const tin = `${dashed(root)}-${branch}`;
      return {
        key: `${digitsOf(w.tin)}-${w.form}-${w.return_key ?? "x"}-${w.sent_at ?? 0}-${i}`,
        root,
        branch,
        form: w.form,
        period: w.amended ? (period + AMENDED).replace(/^ · /, "") : period,
        ...owner,
        sent: w.sent_at,
        find: findable(owner.name, tin, owner.branchName, w.form, w.form_name, periodShort(w.period), periodLong(w.period)),
        findOwner: findable(owner.name, tin),
      };
    })
    .sort((a, b) => (b.sent ?? 0) - (a.sent ?? 0));
}

/** "Santos Bakery", or "Santos Bakery · Cebu branch" for a branch. */
export function whoOf(row: { name: string; branchName: string; branch: string }): string {
  return row.branch === HEAD_OFFICE ? row.name : `${row.name} · ${row.branchName}`;
}

/** Which rows show: one TIN's or all, one branch's or all, and every typed word somewhere in the row. */
export function shownRows<T extends { root: string; branch: string; find: string; findOwner: string }>(
  rows: readonly T[],
  by: { root: string | null; branch: string | null; query: string; ownerOnly?: boolean },
): T[] {
  const words = by.query.toLowerCase().split(/\s+/).filter(Boolean);
  return rows.filter(
    (r) =>
      (by.root === null || r.root === by.root) &&
      (by.branch === null || r.branch === by.branch) &&
      words.every((w) => (by.ownerOnly ? r.findOwner : r.find).includes(w)),
  );
}

/** One day of the phone's list. */
export interface DayGroup {
  key: string;
  heading: string;
  rows: Row[];
}

/** The rows under a heading for each day, in the order they came. */
export function dayGroups(rows: readonly Row[], now: Date): DayGroup[] {
  const groups: DayGroup[] = [];
  let last: number | null = null;
  for (const row of rows) {
    const day = dayNumber(row.at);
    if (day !== last) groups.push({ key: `day-${day}`, heading: dayHeading(row.at, now), rows: [] });
    last = day;
    groups[groups.length - 1].rows.push(row);
  }
  return groups;
}

/** How many new letters each TIN has. */
export function newByBox(rows: readonly Row[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const r of rows) if (r.letter.is_new) counts.set(r.root, (counts.get(r.root) ?? 0) + 1);
  return counts;
}

/** A count on a mark: "99+" past 99, "" for none. */
export function badge(n: number): string {
  return n <= 0 ? "" : n > 99 ? "99+" : String(n);
}

/** The letter that opens by itself on a computer: the newest, never a test letter. */
export function firstToOpen(rows: readonly Row[]): string | null {
  return rows.find((r) => !r.letter.test)?.id ?? null;
}

/** The letter after `id` in the list as it shows; null at its end. */
export function nextAfter(rows: readonly Row[], id: string | null): string | null {
  const at = rows.findIndex((r) => r.id === id);
  return at < 0 ? null : (rows[at + 1]?.id ?? null);
}

const TEST_MARK = "test letter";
const joined = (...parts: (string | null | undefined | false)[]): string => parts.filter(Boolean).join(" · ");
/** "· test letter" for a test letter that its title does not name as one. */
const testMark = (row: Row): string | false => row.letter.test && row.form !== null && TEST_MARK;

/**
 * The two lines of a row on the computer. On all taxpayers: whose it is over what it is. On one TIN: what it is, over its branch, or over
 * the time it came where the TIN has one branch only.
 */
export function wideLines(row: Row, one: Box | null): { bold: string; small: string } {
  if (one === null) return { bold: whoOf(row), small: joined(row.title, testMark(row)) };
  return { bold: row.title, small: joined(one.branches.length > 1 ? row.branchName : clockTime(row.at), testMark(row)) };
}

/** The second line of a row on the phone: whose it is on All mail, else its branch. */
export function phoneLine(row: Row, all: boolean): string {
  return joined(all ? whoOf(row) : row.branchName, testMark(row));
}

/** What a screen reader hears of a row. */
export function rowLabel(row: Row, now: Date): string {
  return `${row.letter.is_new ? "New: " : ""}${joined(row.title, testMark(row))}, ${whoOf(row)}, ${nearTime(row.at, now)}${row.letter.is_new ? "" : ", read"}`;
}

/** "1 return has no letter yet", "3 returns have no letter yet". */
export function waitingWords(n: number): string {
  return n === 1 ? "1 return has no letter yet" : `${n} returns have no letter yet`;
}

// ---------------------------------------------------------------- one open letter

/** The words of an open letter, for both looks. */
export interface LetterWords {
  /** Whether the BIR's seal was checked, or that it is a test. */
  tag: string;
  heading: string;
  /** The phone's three lines: "The BIR has your" / "1601C" / "November 2026"; `form` and `period` are null when the letter does not say them. */
  over: string;
  form: string | null;
  formName: string | null;
  period: string | null;
  /** The BIR's own time, or when the letter came in. */
  came: boolean;
  at: number;
}

export function letterWords(letter: MailLetter): LetterWords {
  const named = namedBy(letter);
  const short = periodShort(letter.period);
  const sure = confirms(letter);
  const your = letter.amended ? "your amended" : "your";
  return {
    tag: letter.test ? "Test letter, not from the BIR" : "From the BIR, checked",
    heading: letter.test
      ? named
        ? `A test letter for ${letter.form}, ${short}`
        : "A test letter"
      : sure
        ? `The BIR has ${your} ${letter.form} for ${short}`
        : "A letter from the BIR",
    over: letter.test ? (named ? "A test letter for" : "A test letter") : sure ? `The BIR has ${your}` : "A letter from the BIR",
    form: named ? letter.form : null,
    formName: named ? letter.form_name : null,
    period: named ? periodLong(letter.period) : null,
    came: !sure,
    at: sure ? (letter.bir_received_at as number) : letter.received_at,
  };
}

/** Who a letter says it is from. A test letter's own sender is never shown: Buwiz makes the ones with a form, the person sends the others. */
export function fromOf(letter: MailLetter, text: MailLetterText): string {
  if (letter.test) return letter.form === null ? "Your own address" : "Buwiz";
  return text.from ?? "";
}

/** The return on this device each letter confirmed, by the letter's id. */
export function returnsByLetter(returns: readonly ReturnRow[]): Map<string, ReturnRow> {
  const map = new Map<string, ReturnRow>();
  for (const r of returns) if (r.account_confirmation) map.set(r.account_confirmation.id, r);
  return map;
}

/** The new letters the app's bell tells of, the newest first. One that confirmed a return on this device is that return's own line there. */
export function bellLetters(letters: readonly MailLetter[], boxes: readonly Box[], here: ReadonlyMap<string, ReturnRow>): Row[] {
  return rowsOf(letters.filter((letter) => letter.is_new && !here.has(letter.id)), boxes);
}

/** A name for a place that holds one line: at most `max` characters, the last an ellipsis. */
export function clip(name: string, max: number): string {
  return name.length <= max ? name : `${name.slice(0, max - 1).trimEnd()}…`;
}
