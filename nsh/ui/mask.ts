// Masks for typed numbers: pure format and parse functions, no UI. The kit's TinInput, MoneyInput, PercentInput and
// IntInput call them on every change; screens call formatMoney / formatTin / parseTypedDate to show stored values.
//
// The caret rule (reconcile): an edit is found by comparing the text before it with the text after it. When the input
// reported the selection the edit started from (NSH's onKeyPress comes before the text changes, onSelectionChange gives
// the selection: fields.tsx keeps the last one), the edit is exact; without it the common prefix and suffix are the
// guess, and a typed digit equal to its neighbour is ambiguous. The caret is put after the same number of significant
// characters (digits, the decimal point, a minus) it had in the raw text, so a separator the mask inserts or removes never
// moves the caret across a digit. Deleting a separator alone deletes the significant character beside it (Backspace: the
// one before, Delete: the one after; else the mask would put the separator back and the key would do nothing).
//
// Signs: a minus is part of an amount's text and is always shown (a stored or computed negative is never shown
// positive). Typing or pasting one is allowed only where the field takes negatives; elsewhere the edit is refused whole
// (Masked.rejected) rather than silently made positive.
//
// Money never goes through Number: sign, digits and decimals are handled as strings, so amounts of any length keep every
// digit and rounding is exact decimal rounding (half up, away from zero for negatives).

/** A masked text and where its caret goes (UTF-16 index). */
export interface Masked {
  text: string;
  caret: number;
  /** The edit was refused: text and caret are as they were before it. */
  rejected?: boolean;
  /** Where the selection a refused key was typed over ends: it starts at `caret` and is selected again. */
  end?: number;
  /** The mask shortened an otherwise acceptable edit at its length limit. */
  overLimit?: boolean;
}

/** A selection in a text (UTF-16 units), as NSH's onSelectionChange reports it; a caret has start equal to end. */
export interface TextSelection {
  start: number;
  end: number;
}

/** What a mask does with the significant characters it is given: the kept ones (one flag each) and the text. */
export interface MaskResult {
  /** keep[i]: the i-th significant character of the input is in the output. */
  keep: boolean[];
  /** The formatted text. */
  text: string;
}

/** A mask: which characters count, and how the counted ones are formatted. */
export interface Mask {
  /** The character is part of the value (a digit, the point); everything else is dropped or is a separator. */
  significant: (ch: string) => boolean;
  /** Formats the significant characters, in order. */
  format: (sig: string) => MaskResult;
  /**
   * Looks at the text an edit inserted before the mask does: the text to take in its place, or null to refuse the whole
   * edit (the box keeps what it showed). `typed`: it came from key presses, so it is only cleaned (a minus nobody may type
   * is dropped, the digits beside it stay); otherwise it is a paste and judged as a whole. Only reconcile calls it, so
   * applyMask (a stored value on its way to the screen) is never refused.
   */
  insert?: (inserted: string, typed: boolean) => string | null;
  /** Whether these significant characters exceed the mask's length limit, when it has one. */
  overLimit?: (sig: string) => boolean;
}

const isDigit = (ch: string) => ch >= "0" && ch <= "9";

/** Only the digits of a text: "000-123 453" -> "000123453". */
export function digitsOnly(text: string): string {
  let out = "";
  for (const ch of String(text ?? "")) if (isDigit(ch)) out += ch;
  return out;
}

function sigOf(text: string, mask: Mask): string {
  let out = "";
  for (const ch of text) if (mask.significant(ch)) out += ch;
  return out;
}

/** Position in `text` just after its `count`-th significant character (0: the start). */
function caretAfter(text: string, count: number, mask: Mask): number {
  if (count <= 0) return 0;
  let seen = 0;
  for (let i = 0; i < text.length; i++) {
    if (mask.significant(text[i])) {
      seen++;
      if (seen === count) return i + 1;
    }
  }
  return text.length;
}

/** What an edit did to the text before it: `removed` characters from `at` became `ins`. */
interface Edit {
  at: number;
  removed: number;
  ins: string;
  /** A delete that took the characters before the caret (Backspace) or after it (Delete). */
  dir: "back" | "forward";
}

function findEdit(prev: string, next: string, caret?: number, before?: TextSelection): Edit {
  // The selection the edit started from says exactly what it did, when the texts agree with it.
  if (before && Number.isInteger(before.start) && Number.isInteger(before.end)) {
    const a = Math.min(before.start, before.end);
    const b = Math.max(before.start, before.end);
    if (a >= 0 && b <= prev.length) {
      const grew = next.length - (prev.length - (b - a)); // the length of what replaced the selection
      if (grew >= 0 && next.slice(0, a) === prev.slice(0, a) && next.slice(a + grew) === prev.slice(b)) {
        return { at: a, removed: b - a, ins: next.slice(a, a + grew), dir: "back" };
      }
      if (a === b && grew < 0) {
        // Characters went and none came, from a caret: Backspace took the ones before it, Delete the ones after it.
        const n = -grew;
        if (a - n >= 0 && next === prev.slice(0, a - n) + prev.slice(a)) return { at: a - n, removed: n, ins: "", dir: "back" };
        if (a + n <= prev.length && next === prev.slice(0, a) + prev.slice(a + n)) return { at: a, removed: n, ins: "", dir: "forward" };
      }
    }
  }
  // The guess: what is left after the common prefix and the common suffix.
  let p = 0;
  while (p < prev.length && p < next.length && prev[p] === next[p]) p++;
  let s = 0;
  while (s < prev.length - p && s < next.length - p && prev[prev.length - 1 - s] === next[next.length - 1 - s]) s++;
  // The caret after the edit settles where an inserted run of equal characters began.
  if (caret !== undefined && Number.isInteger(caret) && caret >= 0 && caret <= next.length) {
    const tail = next.length - caret;
    if (tail <= prev.length && prev.slice(prev.length - tail) === next.slice(caret)) {
      const j = prev.length - tail;
      const at = Math.min(p, j, caret);
      return { at, removed: j - at, ins: next.slice(at, caret), dir: "back" };
    }
  }
  return { at: p, removed: prev.length - p - s, ins: next.slice(p, next.length - s), dir: "back" };
}

/** What an edit put into the text: typed characters or a paste; "" for a deletion. */
export function insertedText(prev: string, next: string, before?: TextSelection): string {
  return findEdit(String(prev ?? ""), String(next ?? ""), undefined, before).ins;
}

/** The box as it was before a refused edit; a key refused over a selection leaves it selected, as the official page does. */
function refusedEdit(prev: string, e: Edit, typed: boolean): Masked {
  return { text: prev, caret: e.at, rejected: true, ...(typed && e.removed > 0 ? { end: e.at + e.removed } : {}) };
}

/** `next` is `prev` with the selection `from` replaced by what was typed (nothing else differs). */
function editFits(prev: string, next: string, from: TextSelection): boolean {
  const a = Math.min(from.start, from.end);
  const b = Math.max(from.start, from.end);
  const grew = next.length - (prev.length - (b - a));
  return a >= 0 && b <= prev.length && grew >= 0 && next.slice(0, a) === prev.slice(0, a) && next.slice(a + grew) === prev.slice(b);
}

/**
 * `next` is `prev` after a deletion made from `from`: the selected run taken out, or the character on either side of a
 * caret. Without `from`, any one run taken out.
 */
function isCut(prev: string, next: string, from?: TextSelection): boolean {
  if (next.length >= prev.length) return false;
  const without = (a: number, b: number) => a >= 0 && b <= prev.length && prev.slice(0, a) + prev.slice(b) === next;
  if (from) {
    const a = Math.min(from.start, from.end);
    const b = Math.max(from.start, from.end);
    return a < b ? without(a, b) : without(a - 1, a) || without(a, a + 1);
  }
  let head = 0;
  while (head < next.length && next[head] === prev[head]) head++;
  let tail = 0;
  while (tail < next.length - head && next[next.length - 1 - tail] === prev[prev.length - 1 - tail]) tail++;
  return head + tail === next.length;
}

/**
 * What an edit that left the box holding `raw` was made on, and from where. `prev` is the text shown and `box` the text
 * the box last reported: keys that come faster than the answers (a burst, an agent's typing) are typed on the box's own
 * text, since NSH drops an answer the box has typed past. The shown text is kept when the selection fits it or `raw` is a
 * deletion from it (the box had taken the answer); the box's own when the selection fits only that; a selection that
 * fits neither (the caret an answer moved is not reported) leaves what was added at the end.
 */
export function editBase(prev: string, box: string | undefined, raw: string, from?: TextSelection): [string, TextSelection | undefined] {
  const end = (t: string) => ({ start: t.length, end: t.length });
  if (box === undefined || box === prev || (from && editFits(prev, raw, from)) || isCut(prev, raw, from)) return [prev, from];
  if (from && editFits(box, raw, from)) return [box, from];
  if (raw.length > prev.length && raw.startsWith(prev)) return [prev, end(prev)];
  if (raw.length > box.length && raw.startsWith(box)) return [box, end(box)];
  return [prev, from];
}

/**
 * The masked result of an edit: `prev` is the text the field showed, `next` the text after the user's edit (typing,
 * deleting, pasting anywhere). `caret`, when known, is the raw caret in `next`; `before`, when known, is the selection the
 * edit started from (in `prev`), which makes the edit exact: typing a digit beside an equal one, and Delete against
 * Backspace on a separator, cannot be told apart from the two texts alone. Hints that do not fit the two texts are ignored.
 * `typed`: what was inserted came from key presses (a paste, and an edit of unknown origin, is judged by Mask.insert as a
 * whole: a pasted "-1,234.00" is refused where a typed minus is only dropped).
 */
export function reconcile(
  prev: string,
  next: string,
  mask: Mask,
  caret?: number,
  before?: TextSelection,
  typed = false,
): Masked {
  prev = String(prev ?? "");
  next = String(next ?? "");
  const e = findEdit(prev, next, caret, before);
  let ins = e.ins;
  if (ins !== "" && mask.insert) {
    const taken = mask.insert(ins, typed);
    if (taken === null) return refusedEdit(prev, e, typed);
    if (taken !== ins) {
      next = next.slice(0, e.at) + taken + next.slice(e.at + ins.length);
      ins = taken;
    }
  }
  let raw = next;
  let rawCaret = e.at + ins.length;
  // Separators deleted alone: delete the significant character beside them instead.
  if (ins === "" && e.removed > 0 && sigOf(prev.slice(e.at, e.at + e.removed), mask) === "") {
    if (e.dir === "forward") {
      let i = e.at;
      while (i < raw.length && !mask.significant(raw[i])) i++;
      if (i < raw.length) {
        raw = next.slice(0, i) + next.slice(i + 1);
        rawCaret = e.at;
      }
    } else {
      let i = e.at - 1;
      while (i >= 0 && !mask.significant(next[i])) i--;
      if (i >= 0) {
        raw = next.slice(0, i) + next.slice(i + 1);
        rawCaret = i;
      }
    }
  }
  const sig = sigOf(raw, mask);
  let count = 0;
  for (let i = 0; i < Math.min(rawCaret, raw.length); i++) if (mask.significant(raw[i])) count++;
  const out = mask.format(sig);
  let kept = 0;
  for (let i = 0; i < count && i < out.keep.length; i++) if (out.keep[i]) kept++;
  const overLimit = mask.overLimit?.(sig) === true;
  return { text: out.text, caret: caretAfter(out.text, kept, mask), ...(overLimit ? { overLimit: true } : {}) };
}

/**
 * The edit from `prev` to `next` with only its inserted text put through `mask.insert` (a typed key or a paste), nothing
 * reformatted: for a box whose focused text stays as typed. A refused insertion leaves `prev` (`rejected`).
 */
export function insertOnly(prev: string, next: string, mask: Mask, typed: boolean, before?: TextSelection): Masked {
  prev = String(prev ?? "");
  next = String(next ?? "");
  const e = findEdit(prev, next, undefined, before);
  if (e.ins === "" || !mask.insert) return { text: next, caret: e.at + e.ins.length };
  const taken = mask.insert(e.ins, typed);
  if (taken === null) return refusedEdit(prev, e, typed);
  return { text: next.slice(0, e.at) + taken + next.slice(e.at + e.ins.length), caret: e.at + taken.length };
}

/** A whole text through a mask, as a paste into an empty field: the caret at the end. Never refused (see Mask.insert). */
export function applyMask(text: string, mask: Mask): string {
  return mask.format(sigOf(String(text ?? ""), mask)).text;
}

// ---------------------------------------------------------------- TIN

/** The TIN's printed groups: 3-3-3 for the taxpayer, 5 for the branch. */
export const TIN_GROUPS = [3, 3, 3, 5] as const;
/** Digits in a full TIN with its branch code. */
export const TIN_LENGTH = 14;

/** Digits as the printed TIN while typing: "0001234" -> "000-123-4"; no trailing dash, at most 14 digits. */
export function formatTinDigits(digits: string): string {
  const d = digitsOnly(digits).slice(0, TIN_LENGTH);
  const parts: string[] = [];
  let at = 0;
  for (const n of TIN_GROUPS) {
    if (at >= d.length) break;
    parts.push(d.slice(at, at + n));
    at += n;
  }
  return parts.join("-");
}

/** The TIN mask: digits only, grouped 3-3-3-5 with dashes, leading zeros kept. */
export const TIN_MASK: Mask = {
  significant: isDigit,
  format(sig) {
    const keep = [...sig].map((_, i) => i < TIN_LENGTH);
    return { keep, text: formatTinDigits(sig) };
  },
};

/**
 * A TIN as printed: every digit given, grouped 3-3-3-5 ("0001234530" -> "000-123-453-0", "1234" -> "123-4"). With a
 * `branch` code the root (its first 9 digits) is followed by the code as written, as the old store wrote it:
 * "000-123-453-00000".
 */
export function formatTin(root: string, branch?: string | null): string {
  const r = digitsOnly(root);
  return branch ? `${formatTinDigits(r.slice(0, 9))}-${branch}` : formatTinDigits(r);
}

// ---------------------------------------------------------------- amounts (strings only)

/** Thousands separators on a run of digits: "1250000" -> "1,250,000". */
export function groupThousands(int: string): string {
  return int.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}

/** A plain amount's parts: its sign, whole digits and decimals; null when the text is not an amount. */
function amountParts(text: string): { neg: boolean; int: string; frac: string } | null {
  const m = /^(-?)(\d*)(?:\.(\d*))?$/.exec(moneyPlain(text));
  if (!m || (m[2] === "" && !m[3])) return null;
  return { neg: m[1] === "-", int: m[2], frac: m[3] ?? "" };
}

/** An amount's one spelling: no separators, no leading or trailing zeros, no "-0"; null when it is not an amount. */
function canonicalAmount(text: string): string | null {
  const a = amountParts(text);
  if (!a) return null;
  const int = a.int.replace(/^0+/, "");
  const frac = a.frac.replace(/0+$/, "");
  if (!int && !frac) return "0";
  return `${a.neg ? "-" : ""}${int || "0"}${frac ? `.${frac}` : ""}`;
}

/** Whether a stored text is a plain decimal amount ("1250.5", "-12", ".5", "1,250.00"; not "1e21", "Infinity", "abc"). */
export function isPlainAmount(text: string): boolean {
  return canonicalAmount(text) !== null;
}

/** Two amounts are the same number ("1250.5" and "1,250.50"); anything that is not an amount is the same only when equal. */
export function sameAmount(a: string, b: string): boolean {
  if (a === b) return true;
  const x = canonicalAmount(a);
  return x !== null && x === canonicalAmount(b);
}

/** Options of the money mask. */
export interface MoneyMaskOptions {
  /** A minus may be typed or pasted (amounts that may go below zero). Default false. A negative amount is shown either way. */
  negative?: boolean;
  /** The official box takes no minus (see refuseMinus): nothing puts one in, while a negative that is there stays and can be edited. */
  noMinus?: boolean;
}

/** What makes an amount negative: a minus (also typed as a dash) and the accounting parentheses. */
const MINUS_SIGNS = "-−–—";

/** Whether a pasted text is a negative: a minus anywhere in it, or an amount in parentheses. */
function pastedNegative(text: string): boolean {
  const t = plainWidth(text);
  return [...t].some((ch) => MINUS_SIGNS.includes(ch)) || /\([^()]*\d[^()]*\)/.test(t);
}

/**
 * The insert rule of a box whose official one takes no minus, over the box's own rule `base`: a typed minus or parenthesis does
 * nothing (null when nothing else was typed, so a selection it was typed over stays), and a pasted negative is refused whole.
 */
function refuseMinus(base: (inserted: string, typed: boolean) => string | null): (inserted: string, typed: boolean) => string | null {
  return (inserted, typed) => {
    if (!typed) return pastedNegative(inserted) ? null : base(inserted, false);
    const kept = [...inserted].filter((ch) => !`${MINUS_SIGNS}()`.includes(plainWidth(ch))).join("");
    return kept === "" && inserted !== "" ? null : base(kept, true);
  };
}

/**
 * The sign and separators of text inserted into a money box. Typed: a minus goes unless negatives are allowed, the rest
 * stays for the mask. Pasted: null (refused) for a negative where they are not allowed, and for separators that could mean
 * two things.
 */
function amountInsert(negative: boolean): (inserted: string, typed: boolean) => string | null {
  return (inserted, typed) => {
    let t = inserted.replace(/\u2212/g, "-");
    if (typed) return negative ? t : t.replace(/-/g, "");
    // Accounting negatives: "(1,234.00)".
    const paren = /^[\s₱]*\(([^()]*\d[^()]*)\)\s*$/.exec(t);
    if (paren) t = `-${paren[1]}`;
    if (/^[\s₱]*-/.test(t) && !negative) return null;
    return amountSeparators(t);
  };
}

/**
 * Separators in a pasted amount, when it has two or more of them (a single "." or "," is left to the mask). Both kinds:
 * the last one is the decimal point when it appears once, has the other kind only before it and is followed by exactly one
 * or two digits ("1,234.56" and "1.234,56" are 1234.56). One kind repeated: it groups thousands when every group after the
 * first has three digits and the first has one to three ("1.234.567", "1,234,567" are 1234567). Anything else is ambiguous:
 * null, and the paste is refused.
 */
function amountSeparators(t: string): string | null {
  const seps = t.match(/[.,]/g);
  if (!seps || seps.length < 2) return t;
  const dots = seps.filter((c) => c === ".").length;
  const commas = seps.length - dots;
  if (dots && commas) {
    const last = Math.max(t.lastIndexOf("."), t.lastIndexOf(","));
    const point = t[last];
    const other = point === "." ? "," : ".";
    const after = /^\d*/.exec(t.slice(last + 1))![0].length;
    if ((point === "." ? dots : commas) !== 1 || after < 1 || after > 2 || t.lastIndexOf(other) > last) return null;
    const body = t.split(other).join("");
    return point === "." ? body : body.replace(",", ".");
  }
  const parts = t.split(dots ? "." : ",");
  const head = digitsOnly(parts[0]).length;
  if (head < 1 || head > 3 || !parts.slice(1).every((p) => digitsOnly(p).length === 3)) return null;
  return parts.join("");
}

/**
 * The money mask while typing: digits, one decimal point and a leading minus; thousands separators on the whole part;
 * leading zeros of the whole part dropped ("007" -> "7", "0.5" stays). The decimals stay as typed: formatMoney on
 * leaving the box writes two of them. A minus that is there is kept; with `negative` unset one cannot be typed or
 * pasted (reconcile refuses the edit).
 */
export function moneyMask(o?: MoneyMaskOptions): Mask {
  return {
    significant: (ch) => isDigit(ch) || ch === "." || ch === "-",
    insert: amountInsert(!!o?.negative),
    format(sig) {
      const keep: boolean[] = new Array(sig.length).fill(false);
      let neg = false;
      let int = "";
      const intAt: number[] = [];
      let dot = false;
      let frac = "";
      for (let i = 0; i < sig.length; i++) {
        const ch = sig[i];
        if (ch === "-") {
          if (i === 0) {
            neg = true;
            keep[i] = true;
          }
        } else if (ch === ".") {
          if (!dot) {
            dot = true;
            keep[i] = true;
          }
        } else if (dot) {
          frac += ch;
          keep[i] = true;
        } else {
          int += ch;
          intAt.push(i);
          keep[i] = true;
        }
      }
      // Leading zeros of the whole part: one stays while it is all zeros.
      let z = 0;
      while (z < int.length - 1 && int[z] === "0") z++;
      for (let k = 0; k < z; k++) keep[intAt[k]] = false;
      int = int.slice(z);
      const text = `${neg ? "-" : ""}${groupThousands(int)}${dot ? `.${frac}` : ""}`;
      return { keep, text };
    },
  };
}


/** Strictly read an amount as typed, or null when it is not one. Group commas must be valid thousands groups. */
export function readAmount(text: string, negative = false): string | null {
  let t = String(text ?? "").trim();
  // Currency marks and spaces around the amount are presentation, never digits; spaces inside it are not.
  const prefix = /^(?:₱|PHP)\s*/i.exec(t);
  if (prefix) t = t.slice(prefix[0].length).trim();
  const suffix = /(?:₱|PHP)\s*$/i.exec(t);
  if (suffix && suffix.index > 0) t = t.slice(0, suffix.index).trim();
  if (t === "") return null;
  let neg = false;
  if (t.startsWith("(") && t.endsWith(")")) {
    if (!negative) return null;
    neg = true;
    t = t.slice(1, -1);
  } else if (t.startsWith("-")) {
    if (!negative) return null;
    neg = true;
    t = t.slice(1);
  }
  if (!/^[\d,]*(?:\.\d*)?$/.test(t) || !/\d/.test(t)) return null;
  const [whole, frac] = t.split(".");
  if (whole.includes(",") && !/^\d{1,3}(?:,\d{3})+$/.test(whole)) return null;
  const plainWhole = whole.replace(/,/g, "");
  if (plainWhole !== "" && !/^\d+$/.test(plainWhole)) return null;
  return `${neg ? "-" : ""}${plainWhole}${frac !== undefined ? `.${frac}` : ""}`;
}

/** Whether focused money text reads as an amount. Empty is zero and valid. */
export function validAmountText(text: string, negative = false): boolean {
  return String(text ?? "").trim() === "" || readAmount(text, negative) !== null;
}

/** Whose comma a money text holds for this focus: the box's grouping, the filer's own, none yet, or not attributable. */
export type CommaState = "none" | "ours" | "filer" | "unsure";

/** The comma state of the text a money box has when it takes focus. */
export function initialCommaState(text: string): CommaState {
  return String(text ?? "").includes(",") ? "ours" : "none";
}

function shapedEdit(before: string, after: string): { inserted: string; removed: number } {
  let p = 0;
  while (p < before.length && p < after.length && before[p] === after[p]) p++;
  let s = 0;
  while (s < before.length - p && s < after.length - p && before[before.length - 1 - s] === after[after.length - 1 - s]) s++;
  return { inserted: after.slice(p, after.length - s), removed: before.length - p - s };
}

/**
 * Whose comma the text holds after an edit, decided only from the edit's shape (no key events). A comma inserted into
 * text with no comma is the filer's; one inserted into or pasted over text that already has one is unsure. Deleting
 * keeps the state, except that a text with no comma starts again at none.
 */
export function nextCommaState(state: CommaState, before: string, after: string): CommaState {
  before = String(before ?? "");
  after = String(after ?? "");
  if (!after.includes(",")) return "none";
  const edit = shapedEdit(before, after);
  if (edit.inserted.length === 0) return state;
  if (!edit.inserted.includes(",")) return state;
  const beforeHadComma = before.includes(",");
  if (edit.inserted.length === 1) return beforeHadComma ? "unsure" : "filer";
  return before === "" || !beforeHadComma ? "filer" : "unsure";
}

function unsignedAmountBody(text: string): string | null {
  let t = String(text ?? "").trim();
  const prefix = /^(?:₱|PHP)\s*/i.exec(t);
  if (prefix) t = t.slice(prefix[0].length).trim();
  const suffix = /(?:₱|PHP)\s*$/i.exec(t);
  if (suffix && suffix.index > 0) t = t.slice(0, suffix.index).trim();
  if (t.startsWith("(") && t.endsWith(")")) t = t.slice(1, -1);
  else if (t.startsWith("-")) t = t.slice(1);
  return t === "" ? null : t;
}

/**
 * Read amount text by comma attribution. The box's own separators (and none yet) are ignored wherever editing moved
 * them. A filer comma is strict while focused; only on leaving, a single comma with one or two digits after it and no
 * point is the decimal mark. An unsure comma is strict always.
 */
export function readAmountWithCommas(text: string, state: CommaState, negative = false, leaving = false): string | null {
  const raw = String(text ?? "");
  if (state === "ours" || state === "none") return readAmount(raw.replace(/,/g, ""), negative);
  const strict = readAmount(raw, negative);
  if (strict !== null || state !== "filer" || !leaving) return strict;
  const body = unsignedAmountBody(raw);
  if (!body || body.includes(".") || (body.match(/,/g) ?? []).length !== 1) return null;
  const [whole, frac] = body.split(",");
  if (!/^\d+$/.test(whole) || !/^\d{1,2}$/.test(frac)) return null;
  const at = raw.indexOf(",");
  let converted = `${raw.slice(0, at)}.${raw.slice(at + 1)}`;
  if (frac.length === 1) converted = `${converted.slice(0, at + 2)}0${converted.slice(at + 2)}`;
  return readAmount(converted, negative);
}

/** Whether amount text reads under its comma attribution. Empty is zero and valid. */
export function validAmountWithCommas(text: string, state: CommaState, negative = false, leaving = false): boolean {
  return String(text ?? "").trim() === "" || readAmountWithCommas(text, state, negative, leaving) !== null;
}

/** The money mask with no minus to type. */
export const MONEY_MASK = moneyMask();

/**
 * Whether a number box shows an amount of zero ("0", "0.00", "-0.0", "₱ 0"): it has a digit and nothing but zeros and the
 * marks of an amount. An empty text is not (nothing to replace), nor is text that is not an amount ("1e21", "abc").
 */
export function isZeroAmount(text: string): boolean {
  const t = String(text ?? "");
  return /\d/.test(t) && /^[₱\s,.\-0]*$/.test(t);
}

/** The plain numeric string of a money text: "1,250,000.50" -> "1250000.50", "₱ -12" -> "-12"; "" stays "". */
export function moneyPlain(text: string): string {
  const raw = String(text ?? "").trim();
  const paren = /^\((.*)\)$/.exec(raw);
  const body = (paren ? paren[1] : raw).replace(/[₱,\s]/g, "");
  return `${paren ? "-" : ""}${body}`;
}

/**
 * The money mask's validation while a box has the keys: the same characters and paste rules, but no grouping and no
 * leading-zero rewrite. Commas already in the amount (or typed as separators) stay while focused and are stripped with
 * the other grouping on blur; digits and one decimal point leave the text exactly as typed.
 */
export function moneyEntryMask(o?: MoneyMaskOptions): Mask {
  const base = moneyMask(o);
  return {
    // Commas are separators already in a filled amount (or typed as one); the digits and one decimal point are the number.
    significant: (ch) => base.significant(ch) || ch === ",",
    insert: o?.noMinus ? refuseMinus((inserted) => inserted) : base.insert,
    format(sig) {
      const keep: boolean[] = new Array(sig.length).fill(false);
      let neg = false;
      let dot = false;
      let out = "";
      for (let i = 0; i < sig.length; i++) {
        const ch = sig[i];
        if (ch === "-") {
          if (i === 0 && !neg) {
            neg = true;
            out += ch;
            keep[i] = true;
          }
        } else if (ch === ".") {
          if (!dot) {
            dot = true;
            out += ch;
            keep[i] = true;
          }
        } else {
          out += ch;
          keep[i] = true;
        }
      }
      return { keep, text: out };
    },
  };
}

/**
 * What the official page does with a point in a whole box: its keys take digits only, or leaving the box rounds the amount to
 * whole pesos or cuts its centavos off.
 */
export type WholeEntry = "digits" | "round" | "cut";

/** Full-width digits, points, commas, minuses and parentheses as the plain ones. */
function plainWidth(text: string): string {
  let out = "";
  for (const ch of text) {
    const code = ch.charCodeAt(0);
    out += (code >= 0xff10 && code <= 0xff19) || (code >= 0xff0c && code <= 0xff0e) || code === 0xff08 || code === 0xff09 ? String.fromCharCode(code - 0xfee0) : ch;
  }
  return out;
}

/**
 * The insert rule of a box that takes digits only, over the box's own rule `base`. A typed point or comma does nothing, as on
 * the official page: null when nothing else was typed, so a selection it was typed over stays. A pasted number with a
 * fraction ("1,234.50", "1234,50") is refused, and a fraction of zeros is dropped.
 */
function wholeInsert(base: (inserted: string, typed: boolean) => string | null): (inserted: string, typed: boolean) => string | null {
  return (inserted, typed) => {
    const t = plainWidth(inserted);
    if (typed) return base(t.replace(/[.,]/g, ""), true) || null;
    if (/^[\s.,]*$/.test(t)) return null;
    // One comma with one or two digits after it is a decimal comma, not a thousands one.
    const comma = t.includes(".") ? null : /^([^,]*),(\d{1,2})(?!\d)[^,]*$/.exec(t);
    if (comma) return /[1-9]/.test(comma[2]) ? null : base(comma[1], false);
    return wholeOnly(base(t, false));
  };
}

/** A pasted number with its ".00" dropped; null when anything but zeros follows the point (or it was refused already). */
function wholeOnly(t: string | null): string | null {
  if (t === null) return null;
  const point = t.lastIndexOf(".");
  if (point < 0) return t;
  return /^[0\s]*(?:₱|PHP|%)?\s*$/i.test(t.slice(point + 1)) ? t.slice(0, point) : null;
}

/**
 * The entry mask of a box whose official keys take digits only (`wholenumber`): digits, and a leading minus where the box takes
 * negatives (see wholeInsert). A point already in the box (a value saved with centavos) stays, so editing never changes the
 * saved centavos behind the filer's back.
 */
export function wholeEntryMask(o?: MoneyMaskOptions): Mask {
  const base = moneyEntryMask(o);
  const insert = wholeInsert(amountInsert(!!o?.negative));
  return { significant: base.significant, format: base.format, insert: o?.noMinus ? refuseMinus(insert) : insert };
}

/**
 * The line under a digits-only box for what an edit put in (insertedText): a point was typed (it did nothing, and the digits
 * after it go on the number), or a paste was refused (its first 30 characters are named). Null when there is nothing to say.
 */
export function wholeEntryNote(inserted: string, mask: Mask, typed: boolean, unit: "pesos" | "numbers"): string | null {
  if (inserted.trim() === "") return null;
  if (typed) return plainWidth(inserted).includes(".") ? `Whole ${unit} only.` : null;
  if (!mask.insert || mask.insert(inserted, false) !== null) return null;
  return `This box takes whole ${unit}. ${pastedName(inserted)} was not pasted.`;
}

/** A refused paste as a line names it: on one line, its first 30 characters. */
function pastedName(inserted: string): string {
  const said = [...inserted.trim().replace(/\s+/g, " ")];
  return said.length > 30 ? `${said.slice(0, 30).join("")}…` : said.join("");
}

/** The line under a box that takes no minus for a refused negative paste; null when there is nothing to say (a typed minus does nothing). */
export function minusEntryNote(inserted: string, typed: boolean, unit: "amount" | "number"): string | null {
  if (typed || !pastedNegative(inserted)) return null;
  return `This box takes no negative ${unit}. ${pastedName(inserted)} was not pasted.`;
}

/** The digits of `int`.`frac` rounded to `places` decimals, half up, on the digits themselves. */
function roundDecimals(int: string, frac: string, places: number): [string, string] {
  if (frac.length <= places) return [int, frac.padEnd(places, "0")];
  let digits = int + frac.slice(0, places);
  if (frac[places] >= "5") {
    const d = digits.split("");
    let i = d.length - 1;
    while (i >= 0 && d[i] === "9") d[i--] = "0";
    if (i >= 0) d[i] = String(Number(d[i]) + 1);
    else d.unshift("1");
    digits = d.join("");
  }
  const cut = digits.length - places;
  return [digits.slice(0, cut), digits.slice(cut)];
}

/**
 * "1,234.50" from an amount, written on the digits themselves (no Number: any length, exact rounding): empty stays
 * empty, text that is not a plain decimal ("abc", "1e21", "Infinity") stays as it is. More than two decimals round half
 * up ("1.255" is "1.26", "2.675" is "2.68", "1.005" is "1.01"; a negative rounds away from zero); a negative that rounds
 * to zero is "0.00", never "-0.00". `whole`: whole pesos ("1,234"); a typed fraction stays as typed so the box's own message
 * explains it. `round` false: decimals past the second stay as they are ("1.255" is "1.255", "1.5" is "1.50"): how a box
 * shows a stored value without changing it. The old app's formatMoney (the old shell's form_page.js) did this through Number and
 * toFixed.
 */
export function formatMoney(text: string, whole = false, round = true): string {
  const raw = String(text ?? "");
  const a = amountParts(raw);
  if (raw.trim() === "" || !a) return raw;
  if (whole && /[1-9]/.test(a.frac)) return raw;
  let int = a.int.replace(/^0+(?=\d)/, "") || "0";
  let frac = a.frac;
  if (!whole) [int, frac] = round || frac.length <= 2 ? roundDecimals(int, frac, 2) : [int, frac];
  const neg = a.neg && /[1-9]/.test(int + frac);
  const grouped = `${neg ? "-" : ""}${groupThousands(int)}`;
  return whole ? grouped : `${grouped}.${frac}`;
}

/**
 * The whole pesos of an amount, on the digits themselves, as the official page makes them when the box is left. "round": JavaScript's
 * Math.round, half up toward the larger number ("1234.50" is 1235, "-1234.50" is -1234). "cut": the amount at centavos without
 * them ("1234.50" is 1234). Text that is not an amount stays as it is.
 */
function wholePesos(text: string, how: "round" | "cut"): string {
  const a = amountParts(text);
  if (!a) return text;
  const half = a.neg && /^50*$/.test(a.frac);
  const [int] = how === "cut" ? roundDecimals(a.int, a.frac, 2) : roundDecimals(a.int, half ? "" : a.frac, 0);
  return `${a.neg && /[1-9]/.test(int) ? "-" : ""}${int || "0"}`;
}

/**
 * What a whole box settles on when the filer leaves it after an edit, made the way its official box makes it. "digits": only a
 * value saved with centavos has a fraction, and it keeps them, at two decimals. Unset: a fraction stays as typed, for the box's
 * own message.
 */
export function settleWhole(text: string, entry?: WholeEntry): string {
  if (entry === "round" || entry === "cut") return formatMoney(wholePesos(text, entry), true);
  const a = entry === "digits" ? amountParts(text) : null;
  if (!a || a.frac.length <= 2) return formatMoney(text, true);
  return formatMoney(`${a.neg ? "-" : ""}${roundDecimals(a.int, a.frac, 2).join(".")}`, true);
}

/**
 * What a money box shows for a value, never another number than the value: grouped by formatMoney (two decimals at least,
 * none rounded away; `whole`: none unless the value holds centavos); anything else (a stored "1e21", text) exactly as it is.
 */
export function shownMoney(value: string, whole = false): string {
  if (!isPlainAmount(value)) return String(value ?? "");
  return formatMoney(value, whole && !/[1-9]/.test(amountParts(value)?.frac ?? ""), false);
}

// ---------------------------------------------------------------- percent and integers

/** A pasted minus ahead of the digits is refused, never made positive by dropping it; typed, it is dropped by the mask. */
function noMinus(inserted: string, typed: boolean): string | null {
  return !typed && /^\s*[-\u2212]/.test(inserted) ? null : inserted;
}

/** Percent while typing: digits and one decimal point, no grouping. A pasted minus or a second point refuses the paste. */
export const PERCENT_MASK: Mask = {
  significant: (ch) => isDigit(ch) || ch === ".",
  insert: (inserted, typed) => (!typed && (inserted.match(/\./g) ?? []).length > 1 ? null : noMinus(inserted, typed)),
  format(sig) {
    let dot = false;
    const keep = [...sig].map((ch) => {
      if (ch !== ".") return true;
      if (dot) return false;
      dot = true;
      return true;
    });
    return { keep, text: [...sig].filter((_, i) => keep[i]).join("") };
  },
};

/** Whole numbers while typing: digits only, at most `max` of them (none: no limit). Leading zeros stay (codes). */
export function intMask(max?: number): Mask {
  return {
    // The decimal point is significant so decimal text reaches the writer whole and is
    // refused there with the box's whole-number message; dropping it would concatenate
    // the fraction into the integer ("1,234.50" becoming 123450) without a word.
    significant: (ch) => isDigit(ch) || ch === ".",
    insert: noMinus,
    overLimit: max === undefined ? undefined : (sig) => [...sig].length > max,
    format(sig) {
      const keep = [...sig].map((_, i) => max === undefined || i < max);
      return { keep, text: [...sig].filter((_, i) => keep[i]).join("") };
    },
  };
}

/** A whole percent (the official page's `wholenumber` filter on a rate box): see wholeInsert. */
export const WHOLE_PERCENT_MASK: Mask = {
  significant: PERCENT_MASK.significant,
  format: PERCENT_MASK.format,
  insert: wholeInsert((inserted, typed) => (typed ? inserted.replace(/[-−]/g, "") : PERCENT_MASK.insert!(inserted, false))),
};

// ---------------------------------------------------------------- dates

// The date helpers live in lib/dates.ts (the one source); these names stay so no caller changes.
export { DATE_ERROR, formatIso, formatLongDate, formatMDY, parseTypedDate, shownDate } from "../lib/dates";
export type { YMD as Ymd } from "../lib/dates";
