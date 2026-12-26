// Text entry: TextField (the one wrapper of nsh/base's Input), Field and FieldGrid, FormActions, PinCells/DigitCells (a text input over drawn cells; OtpInput in a terminal),
// and the masked fields on TextField: TinInput, MoneyInput, PercentInput, IntInput, DateField. The masks' rules are in
// mask.ts (pure, tested); here they meet the input: the text is controlled, the caret is put back after a reformat, and
// the selection the input reported before each edit goes to the mask so the edit is read exactly (NSH: onKeyPress comes
// before the text changes, onSelectionChange has the selection; nsh/.nsh/types/nsh/types.d.ts InputHostProps).
import type { InputRef, JSX, ViewRef } from "nsh";
import { cleanup, effect, platform, reduceMotion, signal, Text as NText, untracked, View } from "nsh";
import { Calendar, type CalendarEntry, DatePicker, Input, OtpInput, type OtpInputRef } from "nsh/base";
import { AppButton } from "./buttons";
import type { IconName } from "./icons";
import { cx, T_H, T_MIN_H, T_MIN_W, T_PX, T_SIZE, TOUCH } from "./look";
import {
  DATE_ERROR, digitsOnly, editBase, formatIso, formatLongDate, formatMDY, formatMoney, formatTinDigits, insertOnly, intMask, isPlainAmount, isZeroAmount, type Mask, insertedText, minusEntryNote, moneyEntryMask, moneyPlain,
  parseTypedDate, PERCENT_MASK, settleWhole, WHOLE_PERCENT_MASK, type WholeEntry, wholeEntryMask, wholeEntryNote, readAmount, readAmountWithCommas, reconcile, sameAmount, shownMoney, TIN_LENGTH, TIN_MASK, type CommaState, initialCommaState, nextCommaState, validAmountWithCommas, type TextSelection, validAmountText,
} from "./mask";
import { Chip } from "./status";
import { Icon, Text } from "./text";
import { PressCard } from "./press";

// ---------------------------------------------------------------- text field

type KeyboardType = "default" | "number-pad" | "decimal-pad" | "numeric" | "numbers-and-punctuation" | "email-address" | "phone-pad" | "url";

/** Props of TextField. */
export interface TextFieldProps {
  value: string;
  /** The text after each edit. */
  onChange: (value: string) => void;
  /** A visible label above the box (12 fg2); also what screen readers call it. */
  label?: string;
  /** What screen readers call it when there is no visible label. */
  accessibilityLabel?: string;
  accessibilityDescribedBy?: ViewRef | null;
  /** A line under the box, 12 fg3. */
  hint?: string;
  /** An error: true for the danger border alone, a string for the message under the box too. */
  error?: string | boolean;
  placeholder?: string;
  disabled?: boolean;
  /** Read-only from elsewhere (the tax profile, a computed amount): the hover fill, a lock, no editing. */
  locked?: boolean;
  /** Width in points; unset, its container's. */
  width?: number;
  /** md: 32 tall, sm: 28 (44 on touch either way). */
  size?: "md" | "sm";
  /**
   * No box of its own: no border, fill or padding, and no ring while it has the keys, 14-point text. For a search line that sits
   * in a row of its own (the command palette's, whose icon and Esc key are beside it); the row draws the frame.
   */
  bare?: boolean;
  /** The sign-in pages' field: 46 points tall (48 on Android), radius 10, a 13-point label and 14-point text. */
  large?: boolean;
  /** Right-aligned text (amounts, percents), centred (the phone TIN grid's digits). */
  align?: "left" | "right" | "center";
  /** Tabular figures (TINs, amounts, dates). */
  tabular?: boolean;
  /** A leading icon. */
  icon?: IconName;
  /** A unit before the text (₱). */
  prefix?: string;
  /** A unit after the text (%). */
  suffix?: string;
  /** Text right behind the box's own, in its size and colour, that is no part of it: a whole amount's ".00". */
  tail?: string;
  /** Something at the end of the box (a calendar button). */
  trailing?: JSX.Element;
  /** Hidden text (passwords, PINs). */
  masked?: boolean;
  keyboardType?: KeyboardType;
  autoCapitalize?: "none" | "sentences" | "words" | "characters";
  autoComplete?: string;
  maxLength?: number;
  autoFocus?: boolean;
  /** Select the whole text when the input takes the focus (used for a programmatic re-edit, not for later taps). */
  selectTextOnFocus?: boolean;
  returnKeyType?: "default" | "done" | "go" | "next" | "search" | "send";
  onFocus?: () => void;
  onBlur?: () => void;
  /** The box was pressed or its text edited (a paste too), whether or not it had the keyboard already (it reports no new focus then). */
  onPicked?: () => void;
  onSubmit?: () => void;
  /** The caret or selection moved (UTF-16 units). */
  onSelectionChange?: (e: { start: number; end: number }) => void;
  /** Before the text changes: the typed text, "Backspace" or "Enter". */
  onKeyPress?: (e: { key: string }) => void;
  /** The input's ref, to focus it or set its selection. */
  inputRef?: (ref: InputRef) => void;
  testID?: string;
}

/** A text box: 32 tall (44 on touch), radius 8, the strong border, the accent while it has the keys, danger on error. */
export function TextField(props: TextFieldProps) {
  const sm = () => props.size === "sm";
  const message = () => (typeof props.error === "string" && props.error ? props.error : "");
  const flat = () => !!props.locked || !!props.disabled;
  const messageRef = signal<ViewRef | null>(null);
  return (
    <View class="min-w-0 gap-1" style={{ width: props.width }}>
      <If when={props.label}>
        <Text variant={props.large ? "body" : "meta"} tone="fg2">{props.label}</Text>
      </If>
      <View
        onTouchStart={props.onPicked ? () => props.onPicked?.() : undefined}
        class={cx(
          "flex-row items-center gap-1.5",
          props.bare
            ? TOUCH ? T_MIN_H : "h-8"
            : cx(
                props.large ? "rounded-[10px] border" : "rounded-(--radius-row) border",
                // A centred box is a cell of the phone TIN grid: 47 pt wide on a 320 pt phone, where 10 pt sides cut
                // the third digit. It keeps 4 pt, like the locked cell (controls/model.ts readBoxPad).
                props.align === "center" ? "px-1" : props.large ? "px-0" : "px-2.5",
                // The large field is one fixed height, so its input (h-full) fills it: a press anywhere in the box focuses it.
                props.large ? (T_PX > 46 ? "h-12" : "h-11.5") : TOUCH ? T_MIN_H : sm() ? "h-7" : "h-8",
                flat() ? "border-border bg-hover" : "bg-card",
                props.error ? "border-danger" : !flat() && "border-border-strong focus-within:border-accent-blue",
              ),
          props.disabled && "opacity-60",
        )}
      >
        <If when={props.icon}>
          <Icon name={props.icon as IconName} size={14} tone="fg3" />
        </If>
        <If when={props.prefix}>
          <Text variant="meta" tone="fg3">{props.prefix}</Text>
        </If>
        <Input
          ref={(r: InputRef) => props.inputRef?.(r)}
          testID={props.testID}
          value={props.value}
          onChange={(e) => {
            // A paste, a cut or an undo from the menu presses no key: the edit itself is the pick.
            props.onPicked?.();
            props.onChange(e.value);
          }}
          placeholder={props.placeholder}
          readonly={props.locked}
          disabled={props.disabled}
          masked={props.masked}
          keyboardType={props.keyboardType}
          autoCapitalize={props.autoCapitalize}
          // Names and addresses are filed as typed: no autocorrection, smart quotes or text replacement, in any box.
          autoCorrect={false}
          autoComplete={props.autoComplete as never}
          maxLength={props.maxLength}
          autoFocus={props.autoFocus}
          selectTextOnFocus={props.selectTextOnFocus}
          returnKeyType={props.returnKeyType}
          accessibilityLabel={props.label ?? props.accessibilityLabel}
          accessibilityDescribedBy={props.accessibilityDescribedBy ?? (message() ? messageRef() : null)}
          onFocus={() => props.onFocus?.()}
          onBlur={() => props.onBlur?.()}
          onSubmit={() => props.onSubmit?.()}
          onSelectionChange={props.onSelectionChange}
          onKeyPress={
            props.onPicked
              ? (e) => {
                  props.onPicked?.();
                  props.onKeyPress?.(e);
                }
              : props.onKeyPress
          }
          class={cx(
            "h-full min-w-0 flex-1 bg-transparent caret-accent-blue placeholder:text-subtle-foreground selection:bg-accent-blue-soft",
            props.bare || props.large ? "text-emph font-normal" : "text-body",
            // The large field's sides are the input's own, so the whole box takes the press.
            props.large && "px-3",
            flat() ? "text-muted-foreground" : "text-foreground",
            props.align === "right" && "text-right",
            props.align === "center" && "text-center",
            props.tabular && "tabular-nums",
          )}
        />
        <If when={props.tail}>
          <Text testID={props.testID ? `${props.testID}-tail` : undefined} class="-ml-1.5 text-body tabular-nums" tone={flat() ? "fg2" : "fg"}>{props.tail}</Text>
        </If>
        <If when={props.suffix}>
          <Text variant="meta" tone="fg3">{props.suffix}</Text>
        </If>
        <If when={props.locked}>
          <Icon name="lock" size={14} tone="fg3" />
        </If>
        {props.trailing}
      </View>
      <If when={message()}>
        <View ref={(ref: ViewRef) => messageRef.set(ref)}>
          <Text variant="meta" tone="danger">{message()}</Text>
        </View>
      </If>
      <If when={!message() && props.hint}>
        <Text variant="meta" tone="fg3">{props.hint}</Text>
      </If>
    </View>
  );
}

// ---------------------------------------------------------------- masked fields

/** What the masked fields share with TextField (the value and its events are theirs). `inputRef` gives the box's InputRef (focus(), setSelection()). */
export type MaskedFieldProps = Omit<TextFieldProps, "value" | "onChange" | "keyboardType" | "masked" | "maxLength"> & {
  /** Test hook: each text or caret operation this field sends to its native box. */
  writeProbe?: (write: "text" | "caret", start?: number, end?: number) => void;
  /** Money text was left unreadable: what was typed, and the amount text the box kept ("" when it was left blank). */
  onLeftUnreadable?: (typed: string, kept: string) => void;
  /** Whether a zero fallback amount was already stored content (a schedule row that exists), rather than only the host's zero answer to this invalid edit's rollback. */
  amountStored?: () => boolean;
  /** The filer's focused text now differs from the value this focus began with; false again when that edit session ends. */
  onEditedChange?: (edited: boolean) => void;
  /** Money text was left with one comma the filer typed, read as its decimal point ("1500,50" as 1,500.50): what was typed, and what the box shows. */
  onCommaRead?: (typed: string, shown: string) => void;
  /** Money text the filer typed during this focus came to the amount the box showed, and a value set from outside meanwhile won on leaving: what was typed, and what the box shows now. */
  onOutsideKept?: (typed: string, shown: string) => void;
  /** Receives how to leave the box at once, in this turn, as unmount does (no write to the native box): a page that saves before quit or navigation. */
  leaveRef?: (leave: () => void) => void;
  /** Receives how to report the focused box's current text without leaving it: no blur, no rewrite, no focus or edit-state change. */
  readRef?: (read: () => void) => void;
};

interface MaskedProps {
  /** The caller's TextField props (read where used, so they stay live). */
  field: MaskedFieldProps;
  value: string;
  onChange: (value: string) => void;
  mask: Mask;
  /** The text shown for a value, while the box has the keys and while it does not. */
  shown: (value: string, focused: boolean) => string;
  /** The text of the value the filer just typed, before it settles; unset: the shown one. */
  shownTyped?: (value: string) => string;
  /** The value of a shown text. */
  valueOf: (text: string) => string;
  /** Two values mean the same (no reformat from outside, no report on leaving the box). */
  same?: (a: string, b: string) => boolean;
  /** The text a box the filer edited settles on when left (the amount rounded to centavos); unset: the shown one. */
  settle?: (text: string) => string;
  keyboardType: KeyboardType;
  /** No live formatting: focused text is left exactly as the box holds it. */
  noLiveFormat?: boolean;
  /** The box takes digits only, whole pesos or plain numbers: what is typed or pasted goes through the mask's insert rule (with
   *  noLiveFormat too), and a line under the box says when a point did nothing or a paste was refused. */
  digitsOnly?: "pesos" | "numbers";
  /** The official box takes no minus, an amount or a plain number: what is typed or pasted goes through the mask's insert rule, and
   *  a line under the box names a refused negative. */
  noMinus?: "amount" | "number";
  /** Whether focused text reads as a value; when false nothing is reported and the error state shows. */
  valid?: (text: string) => boolean;
  /** Money comma attribution is tracked for this box. */
  commaStates?: boolean;
  /** Money comma reading allows a negative. */
  commaNegative?: boolean;
  /** Leave reports the typed reading without the settle rounding (an opt-in host-refusal surface). */
  reportUnrounded?: boolean;
  /** The zero rendering an untouched zero amount carries as its placeholder instead of text. */
  zeroPlaceholder?: string;
  /** Defaults where the caller sets none. */
  placeholder?: string;
  prefix?: string;
  suffix?: string;
  /** The ".00" of a whole amount, behind the digits (never among them: a digit typed at the end is a peso). It comes when the
   *  box is left, and stays while the box has the keys only if it was there before, so nothing moves under the caret. */
  tail?: string;
  align?: "left" | "right" | "center";
}

// Windows and Linux lose the platform select-all when a recompute writes a box just before keyboard focus: the caret
// collapses to the end after focus, so the first key is appended to the recomputed amount (old on main on both).
// Measured: Windows, the collapse 41-43 ms after focus for a write about 20 ms before it, none at 85-110 ms; Linux, the
// write 17-18 ms before focus and the collapse 34-35 ms after it. macOS replaces as it should and is left alone. The
// bounds are in time because End and the arrow keys do not reach the page as key events; under heavy CPU load the gaps
// can pass them, and then the old append is what happens (the kit's own cause is #405).
const RESELECT_COLLAPSE_MS = 150;
const RESELECT_WRITE_MS = 300;
const RECOMPUTE_RESELECT = platform.os === "windows" || platform.os === "linux";

/**
 * Whether a selection the input reported is the recompute collapse the guard repairs (Windows, Linux; the box armed by an outside
 * write just before its focus): the caret collapsed to the end of a nonempty text within RESELECT_COLLAPSE_MS of that focus, and no
 * key has been seen in the box since its focus. A key, even one that changed no text (Enter, a refused key), makes the caret the
 * filer's. Exported for its test: headless input reports a selection only after a text change, so the box cannot be driven there.
 */
export function isRecomputeCollapse(selection: TextSelection, length: number, sinceFocus: number, keySeen: boolean): boolean {
  return !keySeen && length > 0 && selection.start === length && selection.end === length && sinceFocus <= RESELECT_COLLAPSE_MS;
}

/**
 * A TextField whose text goes through a mask on every edit, the caret kept beside the same digit. The box always shows
 * what was reported: an edit the mask refuses is taken back out of the native box, and leaving a box the filer edited
 * reports the value it settled on (a typed 1.255 shown as 1.26 is 1.26 in the draft too) when that is not the one last
 * reported. A box left unedited never reports: a stored value is shown, not changed.
 *
 * A noLiveFormat box (the money boxes) reports NOTHING while it has the keys: the typed text is the filer's own, there is
 * no race with answers and nothing to debounce. The leave — Tab, Shift+Tab, Enter, a click or tap elsewhere, the page's
 * own forced leave before Check, Queue, Save, Print or navigation — reads what the box holds and reports once, as the
 * official program does. A masked box (percent, whole numbers) still reports as the mask answers each edit.
 *
 * Every way the native text changes comes to `change` as one edit of the text the box showed: typing, Backspace or Delete over
 * a caret or a selection (Cmd+A and Backspace, a drag and Delete), Cut, a paste, a digit over a selection. NSH reports each as a
 * key press (the typed text, or "Backspace" for any deletion, Cut included) BEFORE the change, with the selection the edit
 * started from known from the last onSelectionChange; an emptied box reports "" like any other value.
 *
 * An untouched zero number is empty text with its zero rendering as the placeholder, focused or not, so focus writes
 * nothing and the first digit starts the amount. Platform focus keeps the platform's own selection or click caret; the page's own focus() selects
 * the whole text after focus has landed. Besides that deliberate selection write, Windows and Linux have exactly one more: the narrowly
 * guarded recompute-collapse repair below. No other caret or text is written while the box has the keys.
 */
function MaskedField(props: MaskedProps) {
  let input: InputRef | undefined;
  const focused = signal(false);
  const zeroRule = () => props.zeroPlaceholder !== undefined && !props.field.disabled && !props.field.locked;
  const zeroAmount = (value: string) => zeroRule() && isZeroAmount(value);
  const shownUnfocused = (value: string) => (zeroAmount(value) ? "" : props.shown(value, false));
  const displayShown = (shown: string) => (zeroRule() && isZeroAmount(shown) ? "" : shown);
  const text = signal(shownUnfocused(props.value ?? ""));
  const tailFits = () => /^-?\d[\d,]*$/.test(text());
  const tailAtFocus = signal(false);
  const tail = () => (props.tail && tailFits() && (!focused() || tailAtFocus()) ? props.tail : undefined);
  const same = (a: string, b: string) => (props.same ? props.same(a, b) : a === b);
  const zeroSame = (a: string, b: string) => zeroRule() && isZeroAmount(a) && isZeroAmount(b);
  const sameLiveReport = (a: string, b: string) => a === b || zeroSame(a, b);
  const sameReported = (a: string, b: string) => same(a, b) || zeroSame(a, b);
  // The value last reported or last given: a report is made only when it changes. `edited`: the filer changed it since the
  // box took the keys.
  let last = props.value ?? "";
  let edited = false;
  let editedNotified = false;
  const setEdited = (next: boolean) => {
    edited = next;
    if (editedNotified === next) return;
    editedNotified = next;
    props.field.onEditedChange?.(next);
  };
  // Whether the box's last report was empty, and whether a nonzero outside value answered that report during
  // this focus. The first later edit is the filer's answer instead.
  let lastReportEmpty = false;
  let outsideAfterEmpty = false;
  // The selection the input last reported, and what the current edit started from (taken at its key press): that
  // selection, and whether the key typed a character (a paste or any edit without a key is judged as a paste).
  let selected: TextSelection | undefined;
  let editFrom: TextSelection | undefined;
  let editTyped = false;
  // The text changed at the filer's hands during this focus (even back to what it was).
  let typedThisFocus = false;
  // The text the box last reported while it has the keys. Keys that come faster than the answers (a burst, an agent's
  // typing) are typed on this text, not on the answer: NSH drops an answer the box has typed past.
  let boxText: string | undefined;
  // The full value of an edit the mask shortened at its length limit: reported once on leaving so the host can refuse it whole.
  let overLimitValue: string | undefined;
  // A value that arrives while the box has the keys: applied on blur only when the filer made no edit of their own.
  let outsideValue: string | undefined;
  // The sentence this box draws itself when no form session does it for it; null while focused or readable.
  const leftUnreadable = signal<string | null>(null);
  // The line a box draws after a point that did nothing (digits only) or a refused paste, until the box takes the keys again.
  const entryNote = signal<{ text: string; refused: boolean } | null>(null);
  // The digits typed since a comma that did nothing: one or two of them on leaving were meant as centavos.
  let sinceComma: number | undefined;
  /** Sets that line for one edit that leaves `held` in the box; the line about a point stays while the digits it tells of do. */
  const noteEntry = (inserted: string, typed: boolean, held: string) => {
    if (!props.digitsOnly && !props.noMinus) return;
    const minus = props.noMinus ? minusEntryNote(inserted, typed, props.noMinus) : null;
    const said = minus ?? (props.digitsOnly ? wholeEntryNote(inserted, props.mask, typed, props.digitsOnly) : null);
    if (said) entryNote.set({ text: said, refused: !typed });
    else if (held === "" || untracked(entryNote)?.refused) entryNote.set(null);
    if (!props.digitsOnly) return;
    if (!typed || inserted === "") sinceComma = undefined;
    else for (const ch of inserted) sinceComma = ch === "," ? 0 : sinceComma === undefined ? undefined : sinceComma + 1;
  };
  // The value held outside when this focus began: an unreadable edit rolls the report back to it once.
  let focusValue = props.value ?? "";
  // Whether this box held stored content when the current edit session began; a tentative schedule row does not.
  let storedAtFocus = props.field.amountStored?.() ?? true;
  // F6 (Windows and Linux): an outside write into the unfocused box, followed closely by keyboard focus, can collapse select-all.
  let outsideWriteAt = 0;
  let armWindowsReselect = false;
  let windowsReselectDone = false;
  let windowsFocusAt = 0;
  // A key press reached the box since its focus (onKeyPress comes before any text change).
  let keySeen = false;
  // Set only through the wrapped ref the page receives; a platform Tab, click or tap never sets it.
  let programmaticFocus = false;
  let programmaticFocusToken = 0;
  // Whose comma the money text holds for this focus: the box's grouping, the filer's, none yet, or not attributable.
  let commaState: CommaState = initialCommaState(untracked(text));
  const commaValueOf = (reading: string, leaving: boolean) =>
    props.commaStates ? (readAmountWithCommas(reading, commaState, props.commaNegative, leaving) ?? "") : props.valueOf(reading);
  const commaValid = (reading: string, leaving: boolean) =>
    props.commaStates ? validAmountWithCommas(reading, commaState, props.commaNegative, leaving) : props.valid ? props.valid(reading) : true;
  const writeText = (value: string) => {
    if (untracked(text) !== value) props.field.writeProbe?.("text");
    text.set(value);
  };
  const writeCaret = (start: number, end = start) => {
    props.field.writeProbe?.("caret", start, end);
    input?.setSelection(start, end);
  };
  const report = (value: string) => {
    last = value;
    lastReportEmpty = value === "";
    props.onChange(value);
  };
  // A value set from outside (another box, a reload) shows; the field's own edits come back equal and change nothing.
  effect(() => {
    const value = props.value ?? "";
    // Focused text is never rewritten. A change equal to what this box just reported is its own echo; only a different
    // value is outside, and is held for blur until the filer's own edit supersedes it.
    if (untracked(focused)) {
      // A zero that only answers this box's own empty report is not a new outside edit; it is read again on leaving,
      // where a host that truly holds blank still shows blank and a host that holds zero shows zero.
      const ownEmptyEcho = last === "" && isZeroAmount(value);
      if (!same(value, last) && !ownEmptyEcho) {
        if (lastReportEmpty && last === "") outsideAfterEmpty = true;
        outsideValue = value;
        last = value;
      }
      return;
    }
    last = value;
    const now = untracked(text);
    const emptyIsZero = now === "" && zeroAmount(value);
    // An empty or zero rollback of a schedule row that never stored is not content to put over the filer's
    // refused text: the text stays visible so clearing it is the row's documented way out.
    const unstoredRollback = (value.trim() === "" || zeroAmount(value)) && !storedAtFocus;
    if (!unstoredRollback && !same(props.valueOf(now), value) && !emptyIsZero) {
      if (RECOMPUTE_RESELECT) outsideWriteAt = Date.now();
      writeText(shownUnfocused(value));
    }
  });
  const change = (raw: string) => {
    armWindowsReselect = false;
    const prev = untracked(text);
    if (!untracked(focused)) {
      // A forced leave can blur away the logical edit session while the platform keeps or restores the keys without
      // another focus event. The next edit is a new session measured from the text it actually starts from.
      tailAtFocus.set(untracked(tailFits));
      focused.set(true);
      boxText = undefined;
      overLimitValue = undefined;
      setEdited(false);
      focusValue = props.value ?? "";
      storedAtFocus = props.field.amountStored?.() ?? true;
      leftUnreadable.set(null);
      lastReportEmpty = false;
      outsideAfterEmpty = false;
      commaState = initialCommaState(prev);
      props.field.onFocus?.();
    }
    typedThisFocus = true;
    if (outsideAfterEmpty) outsideAfterEmpty = false;
    const from = editFrom;
    const typed = editTyped;
    editFrom = undefined;
    editTyped = false;
    if (props.noLiveFormat) {
      // Focused text is authoritative and nothing is reported while the box has the keys: the leave reads what the
      // box holds and reports once. No mask rewrite is computed for focused text; a digits-only box and one that
      // takes no minus only refuse what their mask's insert rule refuses (a typed point or minus does nothing, a pasted
      // fraction or negative is refused).
      let held = raw;
      if (props.digitsOnly || props.noMinus) {
        const taken = insertOnly(prev, raw, props.mask, typed, from);
        noteEntry(insertedText(prev, raw, from), typed, taken.text);
        if (taken.text !== raw) {
          if (taken.text === prev) writeText(raw);
          writeText(taken.text);
          writeCaret(taken.caret, taken.end);
          if (taken.text === prev) return;
          held = taken.text;
        }
      }
      text.set(held);
      // An emptied box starts a new amount: its tail comes back when the box is left, not under the keys.
      if (!untracked(tailFits)) tailAtFocus.set(false);
      if (props.commaStates) commaState = nextCommaState(commaState, prev, held);
      // A key and its Backspace are no edit: the amount the focus began with still wins on leaving. Decimal
      // commas are read with the leaving rule here so an amount only knowable on the leave still counts as typed.
      setEdited(!same(commaValueOf(held, true), focusValue));
      return;
    }
    const [on, at] = editBase(prev, boxText, raw, from);
    const next = reconcile(on, raw, props.mask, undefined, at, typed);
    noteEntry(insertedText(on, raw, at), typed, next.text);
    // An edit that changes nothing is taken back: what the box holds after it is the text shown.
    boxText = next.rejected || next.text === prev ? next.text : raw;
    // The native box holds `raw`. A signal that already holds the answer would send nothing: show `raw` first so the
    // answer is a change the box must take.
    if (next.text === prev && raw !== prev) writeText(raw);
    writeText(next.text);
    // The box puts the caret at the end of a text it takes, so a caret that belongs there is not sent: sent, it would
    // arrive after the keys typed since this edit and put the next ones inside the number.
    if (next.rejected || (next.text !== raw && next.caret !== next.text.length)) writeCaret(next.caret, next.end);
    if (next.overLimit) {
      let sig = "";
      for (const ch of raw) if (props.mask.significant(ch)) sig += ch;
      overLimitValue = props.valueOf(sig);
    } else if (!next.rejected) {
      overLimitValue = undefined;
    }
    if (next.rejected) return;
    const value = props.valueOf(next.text);
    setEdited(!same(value, focusValue));
    if (sameLiveReport(value, last)) return;
    report(value);
  };
  // The value a leave would report for this reading, with no write, blur or edit-state change. readRef uses exactly
  // these rules so the pre-close save cannot invent an edit the ordinary leave would not report.
  const settledRead = (reading: string) => {
    const refillWins = outsideAfterEmpty && reading.trim() === "";
    const filerEdited = edited && !refillWins;
    const blankUnstored = reading.trim() === "" && props.field.amountStored && !props.field.amountStored();
    const heldZero = reading.trim() === "" && !blankUnstored && isZeroAmount(props.value ?? "") ? (props.value ?? "") : commaValueOf(reading, true);
    const given = outsideValue ?? props.value ?? "";
    const laidOut = filerEdited ? (props.shownTyped ?? ((v: string) => props.shown(v, false)))(heldZero) : props.shown(given, false);
    const semanticShown = filerEdited && props.settle && !props.reportUnrounded ? props.settle(laidOut) : laidOut;
    // Left unedited, a masked box stands for the value it was given, also one its mask would write otherwise (letters in a TIN box).
    const keepsGiven = !filerEdited && !props.noLiveFormat;
    const parsed = keepsGiven ? given : commaValueOf(props.reportUnrounded && filerEdited ? reading : semanticShown, true);
    const unstoredBlank = typedThisFocus && reading.trim() === "" && props.field.amountStored && !props.field.amountStored();
    const value = overLimitValue ?? parsed;
    const shouldReport = overLimitValue !== undefined
      ? !sameReported(overLimitValue, last)
      : !sameReported(parsed, last) || (props.noLiveFormat && (filerEdited || unstoredBlank));
    return { refillWins, filerEdited, semanticShown, value, shouldReport };
  };

  // Blur and unmount are the same leave. Unmount cannot write the native box away, but the value, unreadable-note
  // callback and the box's blur callback are exactly the blur ones.
  const finishLeave = (write: boolean) => {
        armWindowsReselect = false;
        windowsReselectDone = false;
        const held = text();
        const reading = held;
        const validBlur = commaValid(reading, true);
        if (!validBlur) {
          // The return keeps the fallback amount. A newer outside value held during this focus is that fallback.
          const fallback = outsideValue ?? focusValue;
          // What the box shows again is the fallback the box began from (or a newer outside value). A zero fallback is not proof of
          // stored content in a schedule row: adding the row can make the host answer zero before any cell stores. When the caller
          // says the row is not stored, the truthful fallback is blank.
          const zeroNeverStored = isZeroAmount(fallback) && props.field.amountStored && !props.field.amountStored();
          const kept = props.shown(zeroNeverStored ? "" : fallback, false);
          if (write) writeText(displayShown(kept));
          const hint = held.includes(",") ? " Use a point for centavos, and commas only between thousands." : "";
          if (props.field.onLeftUnreadable) props.field.onLeftUnreadable(held, kept);
          else leftUnreadable.set(`${held} is not an amount. ${kept === "" ? "The box was left blank." : `The box kept ${kept}.`}${hint}`);
        } else {
          const settled = settledRead(reading);
          if (write && !settled.filerEdited && outsideValue !== undefined) writeText(shownUnfocused(outsideValue));
          // Blank is what nullable amounts hold; a zero amount is its placeholder outside focus.
          const shownText = displayShown(settled.semanticShown);
          if (write && shownText !== text()) writeText(shownText);
          if (settled.shouldReport) report(settled.value);
          // A lone comma of the filer's read as the decimal point only now (strictly it is no amount), and the box shows that
          // reading (no outside value won): the caller may say so under the box.
          const commaRead = props.commaStates && commaState === "filer" && reading.includes(",") && readAmountWithCommas(reading, commaState, props.commaNegative, false) === null;
          if (commaRead && (settled.filerEdited || outsideValue === undefined)) props.field.onCommaRead?.(held, settled.semanticShown);
          // B3: the filer typed during this focus but came to the amount the box showed (a key and its Backspace, the same amount
          // typed again), so a value set from outside meanwhile wins: the number changes under the filer's keys, and the caller may
          // say what the return holds now.
          if (!settled.filerEdited && !settled.refillWins && outsideValue !== undefined && typedThisFocus && !sameReported(commaValueOf(reading, true), outsideValue)) {
            props.field.onOutsideKept?.(held, settled.semanticShown);
          }
        }
        // "1234,50" typed is 123450 here: the comma did nothing, and the line says so.
        if (sinceComma === 1 || sinceComma === 2) entryNote.set({ text: `Whole ${props.digitsOnly} only.`, refused: false });
        sinceComma = undefined;
        outsideValue = undefined;
        focused.set(false);
        editFrom = undefined;
        overLimitValue = undefined;
        editTyped = false;
        setEdited(false);
        typedThisFocus = false;
        lastReportEmpty = false;
        outsideAfterEmpty = false;
        programmaticFocus = false;
        programmaticFocusToken++;
        props.field.onBlur?.();
  };

  cleanup(() => {
    if (untracked(focused)) finishLeave(false);
  });
  // The same leave, asked for by the page (its flush before quit or navigation, its going) while the box has the keys.
  props.field.leaveRef?.(() => {
    if (untracked(focused)) finishLeave(false);
  });
  // A pre-close save reads the focused text as a value only. It is not a leave: the keys, the caret, the text and the
  // edit session stay exactly where they are; the blur later still settles and reports whatever the box holds then.
  props.field.readRef?.(() => {
    if (!untracked(focused)) return;
    const reading = untracked(text);
    if (!commaValid(reading, true)) return;
    const settled = settledRead(reading);
    if (settled.shouldReport) report(settled.value);
  });

  return (
    <TextField
      value={text()}
      onChange={change}
      keyboardType={props.keyboardType}
      inputRef={(r) => {
        input = r;
        props.field.inputRef?.({
          focus: () => {
            programmaticFocus = !untracked(focused);
            r.focus();
            if (programmaticFocus) {
              // Native focus gives no "did not land" answer; this bounded request token is the only deterministic age-out.
              const token = ++programmaticFocusToken;
              setTimeout(() => {
                if (token === programmaticFocusToken) programmaticFocus = false;
              }, 250);
            }
          },
          blur: () => r.blur(),
          measure: () => r.measure(),
          reveal: (options?: Parameters<typeof r.reveal>[0]) => r.reveal(options),
          animateLayout: (transition?: Parameters<typeof r.animateLayout>[0]) => r.animateLayout(transition),
          clearSelection: () => r.clearSelection(),
          selectAll: () => r.selectAll(),
          setSelection: (start: number, end?: number) => r.setSelection(start, end),
          insertText: (value: string) => r.insertText(value),
          commitComposition: () => r.commitComposition(),
        });
      }}
      tabular
      label={props.field.label}
      accessibilityLabel={props.field.accessibilityLabel}
      hint={entryNote()?.text ?? props.field.hint}
      error={leftUnreadable() ?? (entryNote()?.refused ? entryNote()!.text : props.field.error)}
      placeholder={zeroAmount(props.value ?? "") ? props.zeroPlaceholder : (props.field.placeholder ?? props.placeholder)}
      disabled={props.field.disabled}
      locked={props.field.locked}
      width={props.field.width}
      size={props.field.size}
      align={props.field.align ?? props.align}
      icon={props.field.icon}
      prefix={props.field.prefix ?? props.prefix}
      suffix={props.field.suffix ?? props.suffix}
      tail={tail()}
      trailing={props.field.trailing}
      autoFocus={props.field.autoFocus}
      returnKeyType={props.field.returnKeyType}
      onSubmit={props.field.onSubmit}
      onPicked={props.field.onPicked}
      testID={props.field.testID}
      onSelectionChange={(e) => {
        if (RECOMPUTE_RESELECT && armWindowsReselect && !windowsReselectDone) {
          const len = untracked(text).length;
          const now = Date.now();
          if (isRecomputeCollapse(e, len, now - windowsFocusAt, keySeen)) {
            // The second and only other deliberate selection write: the measured recompute collapse repair (Windows, Linux).
            windowsReselectDone = true;
            armWindowsReselect = false;
            writeCaret(0, len);
          } else if (keySeen || now - windowsFocusAt > RESELECT_COLLAPSE_MS) {
            armWindowsReselect = false;
          }
        }
        selected = { start: e.start, end: e.end };
        props.field.onSelectionChange?.(e);
      }}
      onKeyPress={(e) => {
        keySeen = true;
        editFrom = selected;
        editTyped = [...e.key].length === 1;
        props.field.onKeyPress?.(e);
      }}
      onFocus={() => {
        // A duplicate focus without a blur is not a new edit session: no reset, rewrite, reselect or renotify.
        if (untracked(focused)) {
          programmaticFocus = false;
          programmaticFocusToken++;
          return;
        }
        tailAtFocus.set(untracked(tailFits));
        focused.set(true);
        keySeen = false;
        boxText = undefined;
        overLimitValue = undefined;
        setEdited(false);
        typedThisFocus = false;
        focusValue = props.value ?? "";
        storedAtFocus = props.field.amountStored?.() ?? true;
        leftUnreadable.set(null);
        entryNote.set(null);
        sinceComma = undefined;
        lastReportEmpty = false;
        outsideAfterEmpty = false;
        if (RECOMPUTE_RESELECT && outsideWriteAt > 0 && Date.now() - outsideWriteAt <= RESELECT_WRITE_MS && !windowsReselectDone) {
          armWindowsReselect = true;
          windowsFocusAt = Date.now();
        }
        outsideWriteAt = 0;
        const before = untracked(text);
        commaState = initialCommaState(before);
        // One of exactly two deliberate selection writes in typed boxes: the page's own focus(), never platform focus.
        if (programmaticFocus) {
          const length = untracked(text).length;
          if (length > 0) writeCaret(0, length);
        }
        programmaticFocus = false;
        programmaticFocusToken++;
        props.field.onFocus?.();
      }}
      onBlur={() => {
        if (!untracked(focused)) return;
        finishLeave(true);
      }}
    />
  );
}

/** Props of TinInput. */
export interface TinInputProps extends MaskedFieldProps {
  /** The digits, up to 14 (9 for the TIN, 5 for the branch code); no dashes. */
  value: string;
  onChange: (digits: string) => void;
}

/** A TIN typed as 000-000-000-00000: digits only, dashes put in while typing, leading zeros kept, tabular figures. */
export function TinInput(props: TinInputProps) {
  return (
    <MaskedField
      field={props}
      value={props.value}
      onChange={props.onChange}
      placeholder="000-000-000-00000"
      mask={TIN_MASK}
      shown={(v) => (/^[\d\s-]*$/.test(v) && digitsOnly(v).length <= TIN_LENGTH ? formatTinDigits(v) : v)}
      valueOf={(t) => digitsOnly(t).slice(0, TIN_LENGTH)}
      keyboardType="number-pad"
    />
  );
}

/** Props of MoneyInput. */
export interface MoneyInputProps extends MaskedFieldProps {
  /** The plain number as text: "1250000.50", "-250", "" for none. A negative value is shown negative whatever `negative` says. */
  value: string;
  /**
   * Nothing is reported while the box has the keys. Leaving it reports the plain number once: digits, one "." and a
   * leading "-", no separators or ₱ ("1250000.50", "-250", "" for none). The leave reads what the box holds; settling
   * centavos is reported as settled ("1.255" reports "1.26") unless unroundedOnLeave is set.
   */
  onChange: (plain: string) => void;
  /** The box takes and reports whole pesos. */
  whole?: boolean;
  /** How an amount without centavos reads: "whole" 1,234, "centavos" 1,234.00 (behind a whole box's digits, once it is left).
   *  Centavos that are there always show. Unset: whole for a whole box. */
  reads?: "whole" | "centavos";
  /** How a whole box takes a point: "digits" lets none in, "round" and "cut" make whole pesos when the box is left. Unset: a fraction
   *  is reported as typed, for the host to refuse. */
  entry?: WholeEntry;
  /** What precedes the digits; "" for a bare number (an excise volume in metric tons, a count of shares). Default ₱. */
  prefix?: string;
  /** A minus may be typed or pasted; unset, a pasted negative is refused and a typed minus does nothing (a negative value that is there stays negative). */
  negative?: boolean;
  /** The official box takes no minus: a typed one does nothing and a pasted negative is refused with a line. A negative that is there
   *  still shows, can be edited and is reported as it is. */
  noMinus?: boolean;
  /** Leave reports the typed reading without centavo rounding (for a host that must refuse it itself). */
  unroundedOnLeave?: boolean;
}

/**
 * An amount: digits and one decimal point, plain digits while it has the keys, thousands separators when left, right-aligned in tabular figures, a ₱
 * before it; leaving the box writes two decimals (formatMoney, on the digits: decimal rounding half up, any length). The
 * value out is the plain numeric string, and the box never shows a number other than the one reported.
 * Nothing is reported while the box has the keys: the value is written once, when the box is left.
 */
export function MoneyInput(props: MoneyInputProps) {
  // A box that takes no minus still reads one that is there.
  const negative = () => props.negative || props.noMinus;
  const mask = () => ({ negative: negative(), noMinus: props.noMinus });
  const readsWhole = () => (props.reads ? props.reads === "whole" : !!props.whole);
  return (
    <MaskedField
      field={props}
      value={props.value}
      onChange={props.onChange}
      prefix={props.prefix ?? "₱"}
      align="right"
      mask={props.entry === "digits" ? wholeEntryMask(mask()) : moneyEntryMask(mask())}
      shown={(v) => shownMoney(v, props.whole || readsWhole())}
      shownTyped={props.whole ? (v) => (isPlainAmount(v) ? formatMoney(v, true, false) : v) : undefined}
      zeroPlaceholder={readsWhole() ? "0" : "0.00"}
      tail={props.whole && !readsWhole() ? ".00" : undefined}
      settle={(t) => {
        if (!props.whole) return readsWhole() ? shownMoney(moneyPlain(formatMoney(t)), true) : formatMoney(t);
        const settled = settleWhole(t, props.entry);
        // Centavos saved in a box that takes digits only stay, grouped; a fraction the host is to refuse stays as typed.
        return props.entry ? shownMoney(moneyPlain(settled), true) : settled;
      }}
      valueOf={(t) => readAmount(t, negative()) ?? ""}
      valid={(t) => validAmountText(t, negative())}
      same={sameAmount}
      keyboardType={props.entry === "digits" ? "number-pad" : "decimal-pad"}
      noLiveFormat
      digitsOnly={props.entry === "digits" ? (props.prefix === "" ? "numbers" : "pesos") : undefined}
      noMinus={props.noMinus ? (props.prefix === "" ? "number" : "amount") : undefined}
      commaStates
      commaNegative={negative()}
      reportUnrounded={props.unroundedOnLeave}
    />
  );
}

/** Props of PercentInput and IntInput. */
export interface NumberTextProps extends MaskedFieldProps {
  value: string;
  onChange: (value: string) => void;
}

/** A percent: digits and one decimal point, right-aligned in tabular figures, a % after it. Reports the text as typed ("12.5"). */
export function PercentInput(props: NumberTextProps & { whole?: boolean }) {
  return (
    <MaskedField
      field={props}
      value={props.value}
      onChange={props.onChange}
      suffix="%"
      align="right"
      mask={props.whole ? WHOLE_PERCENT_MASK : PERCENT_MASK}
      digitsOnly={props.whole ? "numbers" : undefined}
      shown={(v) => v}
      zeroPlaceholder="0"
      valueOf={(t) => t}
      keyboardType={props.whole ? "number-pad" : "decimal-pad"}
    />
  );
}

/** A whole number or a code: digits only (leading zeros kept), at most `maxDigits`, tabular figures. Reports the digits ("0123"). */
export function IntInput(props: NumberTextProps & { maxDigits?: number; zeroEmpty?: boolean }) {
  return (
    <MaskedField
      field={props}
      value={props.value}
      onChange={props.onChange}
      mask={intMask(props.maxDigits)}
      shown={(v) => v}
      zeroPlaceholder={props.zeroEmpty !== false ? "0" : undefined}
      valueOf={(t) => t}
      keyboardType="number-pad"
    />
  );
}

// ---------------------------------------------------------------- date field

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const WEEKDAYS = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

/** A calendar item's content: chevrons, weekday and month names, the year, the day; its color is the item's (state classes). */
function CalendarItem(props: { item: CalendarEntry }) {
  const kind = props.item.kind;
  if (kind === "previous" || kind === "next") return <Icon name={kind === "previous" ? "chevron-left" : "chevron-right"} size={14} tone="fg2" />;
  if (kind === "weekday") return <NText class="text-cap font-medium text-subtle-foreground">{WEEKDAYS[props.item.value] ?? ""}</NText>;
  const label =
    kind === "monthToggle" || kind === "month" ? MONTHS[props.item.value - 1] ?? "" : String(props.item.value);
  const strong = kind === "monthToggle" || kind === "yearToggle";
  return <NText class={cx("text-body tabular-nums", strong ? "font-semibold" : props.item.today ? "font-semibold" : "font-normal")}>{label}</NText>;
}

/** Props of CalendarPicker (the kit's own: DateField and CalendarButton draw it). */
interface CalendarPickerProps {
  /** The picked day as an ISO date (yyyy-mm-dd), or null. */
  value: string | null;
  /** The initial month when there is no selected date. */
  start?: string;
  /** Controlled open state; unset, the picker keeps its own. */
  open?: boolean;
  onOpenChange?: (open: boolean) => void;
  /** A day was picked: its ISO date (yyyy-mm-dd). */
  onPick: (iso: string) => void;
  /** What screen readers call the calendar. */
  label: string;
  triggerID?: string;
  disabled?: boolean;
  /** The first and the last day that can be picked (ISO dates). */
  min?: string;
  max?: string;
}

/** An inline calendar for a date sheet. */
export function CalendarGrid(props: { value: string | null; start: string; min?: string; max?: string; onPick: (iso: string) => void }) {
  return (
    <Calendar
      value={props.value || props.start}
      disabledMatcher={props.min || props.max ? { before: props.min ?? null, after: props.max ?? null } : null}
      previousAccessibilityLabel="Previous month"
      nextAccessibilityLabel="Next month"
      headerClass="mb-2 flex-row items-center justify-between gap-1"
      rowClass="flex-row justify-between"
      itemClass={cx(
        "h-11 min-w-11 items-center justify-center rounded-(--radius-ctl) px-1 text-foreground hover:bg-hover focus:bg-hover data-outside:text-subtle-foreground disabled:opacity-40",
        props.value && "selected:bg-primary selected:hover:bg-primary selected:focus:bg-primary selected:text-primary-foreground",
      )}
      renderItem={(item: CalendarEntry) => <CalendarItem item={item} />}
      onChange={(event) => {
        const date = typeof event.value === "string" ? parseTypedDate(event.value.slice(0, 10)) : null;
        if (date) props.onPick(formatIso(date));
      }}
    />
  );
}

/** The calendar's icon button and its popup (a sheet on touch): the one DatePicker the kit draws, with its look. */
function CalendarPicker(props: CalendarPickerProps) {
  return (
    <DatePicker
      value={props.value || props.start || null}
      open={props.open}
      onOpenChange={(e) => props.onOpenChange?.(e.open)}
      onChange={(e) => {
        const v = typeof e.value === "string" ? parseTypedDate(e.value.slice(0, 10)) : null;
        if (v) props.onPick(formatIso(v));
      }}
      disabled={props.disabled}
      disabledMatcher={props.min || props.max ? { before: props.min ?? null, after: props.max ?? null } : null}
      accessibilityLabel={props.label}
      previousAccessibilityLabel="Previous month"
      nextAccessibilityLabel="Next month"
      offset={6}
      margin={8}
      popupClass={TOUCH ? "rounded-t-(--radius-dialog) bg-card p-4 pb-8" : "rounded-(--radius-card) border border-border bg-raised p-3 shadow-lg"}
      backdropClass="bg-scrim"
      headerClass="mb-2 flex-row items-center justify-between gap-1"
      renderItem={(item: CalendarEntry) => <CalendarItem item={item} />}
      rowClass="flex-row justify-between"
      itemClass={cx(
        "items-center justify-center rounded-(--radius-ctl) px-1 text-foreground hover:bg-hover focus:bg-hover data-outside:text-subtle-foreground disabled:opacity-40",
        props.value && "selected:bg-primary selected:hover:bg-primary selected:focus:bg-primary selected:text-primary-foreground",
        TOUCH ? cx(T_H, T_MIN_W) : "h-8 min-w-8",
      )}
      trigger={
        <View
          testID={props.triggerID}
          role="button"
          accessibilityLabel={props.label}
          class={cx("items-center justify-center rounded-(--radius-ctl) hover:bg-hover active:bg-selected", TOUCH ? cx("-mr-2", T_SIZE) : "-mr-1.5 size-6")}
        >
          <Icon name="calendar" size={14} tone="fg3" />
        </View>
      }
    />
  );
}

/** Props of CalendarButton. */
export interface CalendarButtonProps {
  /** The trigger's testID (and what a test presses). */
  id: string;
  /** The picked day as an ISO date (yyyy-mm-dd), or "" for none. */
  value: string;
  /** A day was picked: its ISO date (yyyy-mm-dd). */
  onPick: (iso: string) => void;
  disabled?: boolean;
  /** The first and the last day that can be picked (ISO dates). */
  min?: string;
  /** See min. */
  max?: string;
}

/**
 * A calendar button on its own: the icon that DateField carries in its box, for a date entered in split boxes (the form page's
 * Year Ended month and year). A press opens the popup (a sheet on touch); a day picked calls onPick with its ISO date.
 */
export function CalendarButton(props: CalendarButtonProps) {
  const open = signal(false);
  return (
    <CalendarPicker
      value={props.value ? props.value.slice(0, 10) : null}
      open={open()}
      onOpenChange={(o) => open.set(o)}
      onPick={props.onPick}
      label="Pick a date"
      triggerID={props.id}
      disabled={props.disabled}
      min={props.min}
      max={props.max}
    />
  );
}

/** Props of DateField. */
export interface DateFieldProps extends MaskedFieldProps {
  /** The stored text: MM/DD/YYYY once it reads as a date, else as typed. */
  value: string;
  /** MM/DD/YYYY as soon as the text reads as a date (12102020, 12-10-2020 and 12/10/2020 alike), else the text. */
  onChange: (value: string) => void;
  min?: string;
  max?: string;
  calendarStart?: string;
  hideCalendar?: boolean;
  numericDisplay?: boolean;
  /** Typed text is reported once when the box is left, never key by key; a calendar pick still reports at once. */
  commitOnBlur?: boolean;
  onPick?: (iso: string) => void;
}

/**
 * A date typed as text or picked from a calendar: the draft gets MM/DD/YYYY as soon as the text reads as a date,
 * leaving the box shows it as "Dec 10, 2020", and a text that is no date shows its message only after leaving the box.
 * With commitOnBlur the draft hears the typing once, on that leave; a calendar pick still reports at once.
 */
export function DateField(props: DateFieldProps) {
  const focused = signal(false);
  const edited = signal(false);
  const open = signal(false);
  let box: InputRef | undefined;
  let programmaticFocus = false;
  let changedWhileFocused = false;
  const typedAnswer = (v: string) => {
    const d = parseTypedDate(v);
    return d ? formatMDY(d) : v;
  };
  const long = (v: string) => {
    const d = parseTypedDate(v);
    return d ? props.numericDisplay ? formatMDY(d) : formatLongDate(d) : v;
  };
  const text = signal(long(props.value ?? ""));
  effect(() => {
    const v = props.value ?? "";
    const now = untracked(text);
    const d = parseTypedDate(now);
    // With commitOnBlur, while the box holds the keys its text stays in the box; a host write or a refusal is picked up on leave.
    if ((d ? formatMDY(d) : now) !== v) {
      if (!untracked(focused)) text.set(long(v));
      else if (!props.commitOnBlur) text.set(v);
    }
  });
  const iso = () => {
    const d = parseTypedDate(text());
    return d ? formatIso(d) : null;
  };
  const bad = () => !focused() && edited() && text().trim() !== "" && !parseTypedDate(text());
  return (
    <TextField
      label={props.label}
      accessibilityLabel={props.accessibilityLabel}
      accessibilityDescribedBy={props.accessibilityDescribedBy}
      hint={props.hint}
      placeholder={props.placeholder ?? "MM/DD/YYYY"}
      disabled={props.disabled}
      locked={props.locked}
      width={props.width}
      size={props.size}
      testID={props.testID}
      autoFocus={props.autoFocus}
      returnKeyType={props.returnKeyType}
      onSubmit={props.onSubmit}
      onPicked={props.onPicked}
      inputRef={(r) => {
        box = r;
        props.inputRef?.({
          focus: () => {
            programmaticFocus = true;
            r.focus();
          },
          blur: () => r.blur(),
          measure: () => r.measure(),
          reveal: (options?: Parameters<typeof r.reveal>[0]) => r.reveal(options),
          animateLayout: (transition?: Parameters<typeof r.animateLayout>[0]) => r.animateLayout(transition),
          clearSelection: () => r.clearSelection(),
          selectAll: () => r.selectAll(),
          setSelection: (start: number, end?: number) => r.setSelection(start, end),
          insertText: (value: string) => r.insertText(value),
          commitComposition: () => r.commitComposition(),
        });
      }}
      tabular
      value={text()}
      error={props.error || (bad() ? DATE_ERROR : false)}
      keyboardType="numbers-and-punctuation"
      onChange={(raw) => {
        edited.set(true);
        changedWhileFocused = true;
        text.set(raw);
        const d = parseTypedDate(raw);
        const answer = d ? formatMDY(d) : raw;
        // Eight digits (08171988) rewrite to MM/DD/YYYY at once, the caret at the end (pitfall 23:
        // the signal takes the raw text and then the answer in the same handler).
        if (d && /^\d{8}$/.test(raw.trim())) {
          text.set(answer);
          box?.setSelection(answer.length, answer.length);
        }
        if (!props.commitOnBlur) props.onChange(answer);
      }}
      onFocus={() => {
        focused.set(true);
        changedWhileFocused = false;
        // The long form becomes the numeric date while the box has the keys.
        const d = parseTypedDate(text());
        if (d) text.set(formatMDY(d));
        if (programmaticFocus) {
          const length = text().length;
          if (length > 0) box?.setSelection(0, length);
        }
        programmaticFocus = false;
        props.onFocus?.();
      }}
      onBlur={() => {
        const raw = text();
        const answer = typedAnswer(raw);
        if (props.commitOnBlur && changedWhileFocused) props.onChange(answer);
        changedWhileFocused = false;
        programmaticFocus = false;
        focused.set(false);
        text.set(long(raw));
        props.onBlur?.();
        if (props.commitOnBlur) {
          const held = props.value ?? "";
          // A local one-date refusal has already rolled the draft and its box value back; a later host refusal
          // reaches the unfocused value sync above. This copy follows the synchronous rollback even when blank.
          if (typedAnswer(held) !== answer) text.set(long(held));
        }
      }}
      trailing={
        <If when={!props.hideCalendar && !props.locked && !props.disabled}>
          <CalendarPicker
            value={iso()}
            start={props.calendarStart}
            open={open()}
            onOpenChange={(o) => open.set(o)}
            label={`Pick ${props.label ?? props.accessibilityLabel ?? "a date"}`}
            triggerID={props.testID ? `${props.testID}-calendar` : undefined}
            min={props.min}
            max={props.max}
            onPick={(iso) => {
              const v = parseTypedDate(iso);
              if (!v) return;
              text.set(focused() || props.numericDisplay ? formatMDY(v) : formatLongDate(v));
              edited.set(true);
              changedWhileFocused = false;
              if (props.onPick) props.onPick(iso);
              else props.onChange(formatMDY(v));
            }}
          />
        </If>
      }
    />
  );
}

// ---------------------------------------------------------------- PIN and codes

/** Props of PinCells. */
export interface PinCellsProps {
  /** 4 for a PIN, 6 for an authenticator code. */
  length: number;
  value: string;
  onChange: (value: string) => void;
  /** The last cell was filled: the code, to check. */
  onComplete?: (value: string) => void;
  /** Bullets instead of digits (a PIN). */
  masked?: boolean;
  error?: boolean;
  disabled?: boolean;
  /** What the code is for, for screen readers. */
  label: string;
  testID?: string;
  /** Receives the function that puts the keys in the cells (a screen hands them on from another box). */
  focusRef?: (focus: () => void) => void;
  onFocus?: () => void;
  onBlur?: () => void;
  /**
   * The sign-in code page's large boxes: this many points wide, 56 tall, 23-point digits, 6 apart and 14 between the two
   * groups. Unset: the kit's boxes.
   */
  large?: { width: number };
}

type DigitCellEditProps = {
  length: number;
  value: string;
  onChange: (value: string) => void;
  onComplete?: (value: string) => void;
  masked?: boolean;
  error?: boolean;
  disabled?: boolean;
  label: string;
  testID?: string;
  focusRef?: (focus: () => void) => void;
  onFocus?: () => void;
  onBlur?: () => void;
  groups: number;
  outerClass?: string;
  outerStyle?: { gap: number };
  groupClass: string;
  cellBaseClass: string;
  cellSizeClass?: string;
  cellStyle?: { width: number; height: number };
  digitClass: string;
  caretClass: string;
};

/** `ch` as an ASCII digit: itself, or a full-width digit's (an East Asian input method's), as the kit's digit mapping. */
function cellDigit(ch: string): string | null {
  if (ch >= "0" && ch <= "9") return ch;
  const full = (ch.codePointAt(0) ?? 0) - 0xff10;
  return full >= 0 && full <= 9 ? String(full) : null;
}

/** What the field lost at its end and what it gained, from `before` to `after` (the kit's diff). */
function cellDiff(before: string, after: string): [number, string] {
  const b = [...before];
  const a = [...after];
  let prefix = 0;
  while (prefix < b.length && prefix < a.length && b[prefix] === a[prefix]) prefix++;
  return [b.length - prefix, a.slice(prefix).join("")];
}

/** Whether an edit's raw text is the pending correction itself (a Backspace that removed only the rejected digit). */
export function cellCorrectionSettles(correcting: string | undefined, raw: string): boolean {
  return correcting !== undefined && raw === correcting;
}

/** The kit's edit: digits append while the code is short; `length` digits at once replace the code when they are a whole-code gesture — a paste or autofill (`pasted`, wherever the caret sits: its diff carries the digit after the caret as a deletion), a pure insertion with nothing deleted — or when nothing of the code is kept. Otherwise the edit keeps the prefix it started from and caps at the length: a digit typed inside a full code inserts where the caret sits and the tail gives way, it is not the paste's replace. */
export function cellEdit(shown: string, deleted: number, inserted: string, length: number, pasted = false): string {
  const digits = [...inserted].map(cellDigit).filter((d): d is string => d !== null);
  const chars = [...shown];
  chars.length = Math.max(0, chars.length - deleted);
  if (length > 0 && digits.length >= length && (chars.length === 0 || deleted === 0 || pasted)) return digits.slice(0, length).join("");
  for (const d of digits) {
    if (chars.length >= length) break;
    chars.push(d);
  }
  return chars.join("");
}

/** The rows of cell indexes for `length` cells in `count` groups, rebuilt whenever either input changes. */
function cellRows(length: number, count: number): number[][] {
  const groups = Math.max(1, Math.min(count, Math.max(1, length)));
  const per = Math.ceil(length / groups);
  const rows: number[][] = [];
  for (let g = 0; g < groups; g++) {
    const row: number[] = [];
    for (let ix = g * per; ix < Math.min((g + 1) * per, length); ix++) row.push(ix);
    if (row.length) rows.push(row);
  }
  return rows;
}

/**
 * One transparent text input over digit cells, for graphical platforms. The input carries the testID and owns the keys;
 * the cells under it are the drawing. A terminal uses nsh/base's OtpInput instead, keeping its text-only layout.
 */
function DigitCellInput(props: DigitCellEditProps) {
  const len = () => Math.max(1, props.length);
  const focused = signal(false);
  const caretOn = signal(true);
  const initial = digitsOnly(props.value ?? "").slice(0, len());
  const field = signal(initial);
  // The code as the user edited it: edits build on this, not on the controlled `value`, which can come back a JS turn late.
  let typed = initial;
  let echoes: string[] = [];
  let input: InputRef | undefined;
  // The change a paste announced is the paste's own: a whole-code one replaces wherever the caret sat.
  // Cleared as the edit's ChangeText arrives, and by a key press of one's own: the edit after it is no paste's.
  let pasteEdit = false;
  let blink: ReturnType<typeof setInterval> | undefined;
  let hold: ReturnType<typeof setTimeout> | undefined;
  let correct: ReturnType<typeof setTimeout> | undefined;
  let correcting: string | undefined;
  let completed: string | undefined;
  // An outside clear can race keys already typed into the native input: its raw text still starts
  // from the code being cleared until the clear's write reaches it.
  let clearFrom: string | undefined;
  let clearTo = "";
  let clearNative: string | undefined;
  cleanup(() => {
    if (blink) clearInterval(blink);
    if (hold) clearTimeout(hold);
    if (correct) clearTimeout(correct);
  });
  const startBlink = (holdMs: number) => {
    if (blink) clearInterval(blink);
    if (hold) clearTimeout(hold);
    blink = undefined;
    hold = undefined;
    caretOn.set(true);
    if (reduceMotion()) return;
    hold = setTimeout(() => {
      blink = setInterval(() => caretOn.set(!untracked(caretOn)), 500);
    }, holdMs);
  };
  // A value or length set from outside is the code edits apply to and the field's text, unless it is the user's own edit echoing back.
  effect(() => {
    const value = digitsOnly(props.value ?? "").slice(0, len());
    const at = echoes.indexOf(value);
    if (at >= 0) {
      echoes = echoes.slice(at + 1);
      return;
    }
    echoes = [];
    if (typed !== value && typed && [...value].length < [...typed].length) {
      clearFrom = untracked(field) || typed;
      clearTo = value;
      clearNative = clearFrom;
    }
    typed = value;
    if (correct) clearTimeout(correct);
    correct = undefined;
    correcting = undefined;
    completed = undefined;
    if (untracked(field) !== value) field.set(value);
  });
  const change = (raw: string) => {
    const pasted = pasteEdit;
    pasteEdit = false;
    // Backspace before a rejected digit's correction lands removes the rejected digit, not a real one:
    // the raw text is then exactly the correction the input was about to write.
    if (cellCorrectionSettles(correcting, raw)) {
      if (correct) clearTimeout(correct);
      correct = undefined;
      correcting = undefined;
      if (untracked(field) !== raw) field.set(raw);
      input?.setSelection(raw.length, raw.length);
      return;
    }
    if (correct) clearTimeout(correct);
    correct = undefined;
    correcting = undefined;
    if (clearFrom !== undefined) {
      const nativeRaw = raw;
      if (pasted && raw === clearFrom) {
        // Exactly the cleared code can also be the stale native copy; the paste event makes this one new input.
        clearFrom = undefined;
        clearTo = "";
        clearNative = undefined;
      } else if (raw.startsWith(clearFrom)) {
        raw = clearTo + raw.slice(clearFrom.length);
        clearNative = nativeRaw;
      } else if (
        clearNative !== undefined &&
        clearNative.startsWith(raw) &&
        clearNative.length === raw.length + 1 &&
        clearFrom.startsWith(raw)
      ) {
        // Backspacing inside the stale copy of a code whose boxes are already empty deletes nothing new.
        clearNative = raw;
        return;
      } else {
        clearFrom = undefined;
        clearTo = "";
        clearNative = undefined;
      }
    }
    const before = untracked(field);
    const [deleted, inserted] = cellDiff(before, raw);
    const shown = typed;
    const next = cellEdit(shown, deleted, inserted, len(), pasted);
    // Correct the native field before the page hears the edit, so a page that clears a complete code cannot have it restored after that answer.
    if (next === raw) {
      if (untracked(field) !== next) field.set(next);
    } else if (next !== before) {
      field.set(next);
      input?.setSelection(next.length, next.length);
    } else {
      field.set(raw);
      correcting = next;
      correct = setTimeout(() => {
        correct = undefined;
        correcting = undefined;
        field.set(next);
        input?.setSelection(next.length, next.length);
      }, 0);
    }
    if (next !== shown) {
      typed = next;
      if (echoes.length === 16) echoes.shift();
      echoes.push(next);
      startBlink(300);
      props.onChange(next);
      if ([...next].length === len()) {
        if (completed !== next) {
          completed = next;
          props.onComplete?.(next);
        }
      } else {
        completed = undefined;
      }
    }
  };
  const rows = () => cellRows(len(), props.groups);
  const code = () => digitsOnly(props.value ?? "").slice(0, len());
  const active = () => Math.min(code().length, len() - 1);
  const cellClass = (ix: number) =>
    cx(
      props.cellBaseClass,
      focused() && !props.disabled && active() === ix ? "border-accent-blue" : props.error ? "border-danger" : "border-border-strong",
      props.cellSizeClass,
    );
  return (
    <View class={cx("relative flex-row", props.outerClass, props.disabled && "opacity-50")} style={props.outerStyle}>
      <View testID={props.testID ? `${props.testID}-cells` : undefined} class={cx("flex-row", props.outerClass)} style={props.outerStyle} accessibilityElementsHidden>
        <Each of={rows()} key={(row) => row[0]}>
          {(row) => (
            <View class={props.groupClass}>
              <Each of={row()} key={(ix) => ix}>
                {(ix) => (
                  <View testID={props.testID ? `${props.testID}-cell-${ix()}` : undefined} class={cellClass(ix())} style={props.cellStyle}>
                    <Text class={props.digitClass}>{code().charAt(ix()) ? (props.masked ? "\u{2022}" : code().charAt(ix())) : ""}</Text>
                    <If when={focused() && !props.disabled && !code().charAt(ix()) && active() === ix()}>
                      <View testID={props.testID ? `${props.testID}-caret` : undefined} class={props.caretClass} style={{ opacity: caretOn() ? 1 : 0 }} />
                    </If>
                  </View>
                )}
              </Each>
            </View>
          )}
        </Each>
      </View>
      <Input
        ref={(r: InputRef) => {
          input = r;
          props.focusRef?.(() => r.focus());
        }}
        testID={props.testID}
        value={field()}
        onChange={(e) => change(e.value)}
        onPress={() => input?.focus()}
        onPressDown={() => input?.focus()}
        onKeyPress={() => {
          pasteEdit = false;
        }}
        onPaste={(e) => {
          if (e.text) pasteEdit = true;
        }}
        onSelectionChange={(e) => {
          // A caret beyond the cells' length belongs to an insertion whose ChangeText is still
          // outstanding (a key, paste, autofill or IME commit); it is never a user-placed caret.
          if (e.start > typed.length || e.end > typed.length) return;
          // While a correction or clear has not caught up with the input, its ChangeText owns the caret.
          if (untracked(field) !== typed) return;
          // The caret stays at the end: nothing is edited in the middle.
          const end = typed.length;
          if (e.start !== end || e.end !== end) input?.setSelection(end, end);
        }}
        onFocus={() => {
          pasteEdit = false;
          focused.set(true);
          startBlink(0);
          props.onFocus?.();
        }}
        onBlur={() => {
          pasteEdit = false;
          focused.set(false);
          if (blink) clearInterval(blink);
          if (hold) clearTimeout(hold);
          blink = undefined;
          hold = undefined;
          props.onBlur?.();
        }}
        masked={props.masked}
        disabled={props.disabled}
        keyboardType="number-pad"
        autoComplete={"one-time-code" as never}
        autoCorrect={false}
        autoCapitalize="none"
        caret={false}
        accessibilityLabel={`${props.label}, ${len()} digits`}
        class="absolute inset-0 border-0 bg-transparent p-0 text-transparent selection:bg-transparent"
      />
    </View>
  );
}

/** PIN and one-time-code cells: 32-point boxes (44 on touch), radius 8, the accent on the cell that takes the next digit. */
export function PinCells(props: PinCellsProps) {
  // A terminal keeps the kit OtpInput's text-only layout. Elsewhere the app's composition puts the testID on the text input itself.
  if (platform.idiom === "terminal") {
    return (
      <OtpInput
        testID={props.testID}
        ref={(r: OtpInputRef) => props.focusRef?.(() => r.focus())}
        onFocus={() => props.onFocus?.()}
        onBlur={() => props.onBlur?.()}
        length={props.length}
        value={props.value}
        onChange={(e) => props.onChange(digitsOnly(e.value))}
        onComplete={(e) => props.onComplete?.(digitsOnly(e.value))}
        masked={props.masked}
        disabled={props.disabled}
        groups={props.length === 6 ? 2 : 1}
        accessibilityLabel={`${props.label}, ${props.length} digits`}
        class={cx("flex-row disabled:opacity-50", props.large ? "gap-3.5" : "gap-3")}
        groupClass="flex-row gap-1.5"
        cellClass={cx(
          "items-center justify-center rounded-(--radius-row) border bg-card font-semibold tabular-nums text-foreground focus:border-accent-blue",
          props.error ? "border-danger" : "border-border-strong",
          props.large ? undefined : cx("text-emph", TOUCH ? "h-12 w-11" : "size-8"),
        )}
        cellStyle={props.large ? { width: props.large.width, height: 56, fontSize: 23 } : undefined}
        caretClass={props.large ? "h-6 w-0.5 rounded-full bg-foreground" : "h-4 w-0.5 rounded-full bg-foreground"}
      />
    );
  }
  return (
    <DigitCellInput
      length={props.length}
      value={props.value}
      onChange={props.onChange}
      onComplete={props.onComplete}
      masked={props.masked}
      error={props.error}
      disabled={props.disabled}
      label={props.label}
      testID={props.testID}
      focusRef={props.focusRef}
      onFocus={props.onFocus}
      onBlur={props.onBlur}
      groups={props.length === 6 ? 2 : 1}
      outerClass={props.large ? "gap-3.5" : "gap-3"}
      groupClass="flex-row gap-1.5"
      cellBaseClass="items-center justify-center rounded-(--radius-row) border bg-card"
      cellSizeClass={props.large ? undefined : cx(TOUCH ? "h-12 w-11" : "size-8")}
      cellStyle={props.large ? { width: props.large.width, height: 56 } : undefined}
      digitClass={cx("font-semibold tabular-nums text-foreground", props.large ? "text-[23px]" : "text-emph")}
      caretClass={props.large ? "h-6 w-0.5 rounded-full bg-foreground" : "h-4 w-0.5 rounded-full bg-foreground"}
    />
  );
}

/** Props of DigitCells. */
export interface DigitCellsProps {
  /** How many digits: 9 for a TIN, 5 for a branch code. */
  length: number;
  /** How many groups the cells are drawn in, a dash between them (3 for a TIN: 000-000-000; 1, the default, for a branch code). */
  groups?: number;
  /** The digits typed so far (no dashes). */
  value: string;
  onChange: (value: string) => void;
  /** The last cell was filled: the digits. */
  onComplete?: (value: string) => void;
  /** The cells lost the keys (a screen that checks a box when it is left). */
  onBlur?: () => void;
  error?: boolean;
  disabled?: boolean;
  /** What the digits are for, for screen readers. */
  label: string;
  testID?: string;
  /** Receives the function that puts the keys in the cells (the box before it hands over its last digit). */
  focusRef?: (focus: () => void) => void;
}

/** A cell of DigitCells, in points: the old app's 24 wide, 32 tall (28 by 44 on touch), 3 apart; groups sit `DIGIT_GROUP_GAP` apart with a dash. */
const DIGIT_CELL = TOUCH ? { w: 28, h: 44 } : { w: 24, h: 32 };
const DIGIT_CELL_GAP = 3;
const DIGIT_GROUP_GAP = 17;

/**
 * The digits of a TIN or a branch code as one cell each (the old DigitCells): one input of `length` cells, drawn in `groups`
 * groups with a dash between them, so 000-123-453 is nine cells in three groups. The last digit calls onComplete (the screen moves
 * the keys on, see focusRef). In a terminal nsh/base's OtpInput keeps its text-only layout; elsewhere the input itself carries the
 * testID so a real-window driver can type into it. The dashes are texts laid over the group gaps and take no press.
 */
export function DigitCells(props: DigitCellsProps) {
  const groups = () => Math.max(1, props.groups ?? 1);
  const per = () => Math.ceil(props.length / groups());
  const groupWidth = () => per() * DIGIT_CELL.w + (per() - 1) * DIGIT_CELL_GAP;
  const dashes = () => Array.from({ length: groups() - 1 }, (_, i) => i);
  if (platform.idiom === "terminal") {
    return (
      <View class="relative self-start">
        <OtpInput
          testID={props.testID}
          ref={(r: OtpInputRef) => props.focusRef?.(() => r.focus())}
          length={props.length}
          value={props.value}
          onChange={(e) => props.onChange(digitsOnly(e.value).slice(0, props.length))}
          onComplete={(e) => props.onComplete?.(digitsOnly(e.value).slice(0, props.length))}
          onBlur={() => props.onBlur?.()}
          disabled={props.disabled}
          groups={groups()}
          accessibilityLabel={`${props.label}, ${props.length} digits`}
          class="flex-row disabled:opacity-50"
          style={{ gap: DIGIT_GROUP_GAP }}
          groupClass="flex-row gap-0.75"
          cellClass={cx(
            "items-center justify-center rounded-(--radius-ctl) border bg-card text-emph font-semibold tabular-nums text-foreground focus:border-accent-blue",
            props.error ? "border-danger" : "border-border-strong",
          )}
          cellStyle={{ width: DIGIT_CELL.w, height: DIGIT_CELL.h }}
          caretClass="h-3.5 w-0.5 rounded-full bg-foreground"
        />
        <Each of={dashes()}>
          {(i) => (
            <View
              testID={props.testID ? `${props.testID}-dash-${i() + 1}` : undefined}
              class="absolute top-0 bottom-0 items-center justify-center"
              style={{ left: (i() + 1) * groupWidth() + i() * DIGIT_GROUP_GAP, width: DIGIT_GROUP_GAP, pointerEvents: "none" }}
            >
              <Text tone="fg3">-</Text>
            </View>
          )}
        </Each>
      </View>
    );
  }
  return (
    <View class="relative self-start">
      <DigitCellInput
        length={props.length}
        value={props.value}
        onChange={(v) => props.onChange(v.slice(0, props.length))}
        onComplete={(v) => props.onComplete?.(v.slice(0, props.length))}
        onBlur={props.onBlur}
        error={props.error}
        disabled={props.disabled}
        label={props.label}
        testID={props.testID}
        focusRef={props.focusRef}
        groups={groups()}
        outerClass=""
        outerStyle={{ gap: DIGIT_GROUP_GAP }}
        groupClass="flex-row gap-0.75"
        cellBaseClass="items-center justify-center rounded-(--radius-ctl) border bg-card"
        cellStyle={{ width: DIGIT_CELL.w, height: DIGIT_CELL.h }}
        digitClass="text-emph font-semibold tabular-nums text-foreground"
        caretClass="h-3.5 w-0.5 rounded-full bg-foreground"
      />
      <Each of={dashes()}>
        {(i) => (
          <View
            testID={props.testID ? `${props.testID}-dash-${i() + 1}` : undefined}
            class="absolute top-0 bottom-0 items-center justify-center"
            style={{ left: (i() + 1) * groupWidth() + i() * DIGIT_GROUP_GAP, width: DIGIT_GROUP_GAP, pointerEvents: "none" }}
          >
            <Text tone="fg3">-</Text>
          </View>
        )}
      </Each>
    </View>
  );
}

// ---------------------------------------------------------------- field layout

/** Props of Field. */
export interface FieldProps {
  label: string;
  /** Read mode: the value as text ("Not set" in fg3 when empty). */
  value?: string | null;
  /** Edit mode: the control (a TextField without its own label). */
  children?: JSX.Element;
  /** The message under the control. */
  error?: string;
  /** The value comes from the head office: in fg2, with a "Head office" chip. */
  inherited?: boolean;
  /** Edit mode: a Switch "Same as head office" in place of the chip. */
  inheritSwitch?: JSX.Element;
  /** Read mode: the test id the value text carries, so a recipe reads the value itself and not its row. */
  valueTestID?: string;
  width?: number;
}

/** A labelled value or control: label 12 fg2 over a 13-point value or the control. */
export function Field(props: FieldProps) {
  const empty = () => props.value === undefined || props.value === null || props.value === "";
  return (
    <View class="min-w-0" style={{ width: props.width }}>
      <View class="mb-1 min-h-5 flex-row items-center gap-2">
        <Text variant="meta" tone="fg2" class="flex-1">{props.label}</Text>
        <If when={props.inheritSwitch}>
          <View class="flex-row items-center gap-1.5">
            <Text variant="cap" tone="fg3">Same as head office</Text>
            {props.inheritSwitch}
          </View>
        </If>
        <If when={!props.inheritSwitch && props.inherited}>
          <Chip label="Head office" icon="git-branch" />
        </If>
      </View>
      <If
        when={props.children}
        else={<Text testID={props.valueTestID} tone={empty() ? "fg3" : props.inherited ? "fg2" : "fg"}>{empty() ? "Not set" : String(props.value)}</Text>}
      >
        {props.children}
        <If when={props.error}>
          <Text variant="meta" tone="danger" class="mt-1">{props.error}</Text>
        </If>
      </If>
    </View>
  );
}

/**
 * Two columns of fields, 16 by 32 apart. A cell shares its row only while it stays at least 280 wide (the 9-digit TIN,
 * the longest placeholder); otherwise it wraps onto its own line. A `full` cell always takes a row.
 */
export function FieldGrid(props: { children?: JSX.Element }) {
  return <View class="w-full min-w-0 flex-row flex-wrap items-start gap-x-8 gap-y-4">{props.children}</View>;
}

/** One cell of a FieldGrid. */
export function FieldCell(props: { full?: boolean; children?: JSX.Element }) {
  return (
    <View class={props.full ? "w-full shrink-0" : "min-w-70 flex-1 basis-0"}>
      {props.children}
    </View>
  );
}

/** Cancel (ghost) and a primary save at the bottom right of a section. */
export function FormActions(props: { onCancel: () => void; onSave: () => void; saveLabel?: string; saveDisabled?: boolean; onSaveDisabledPress?: () => void; testID?: string }) {
  return (
    <View class="mt-5 flex-row justify-end gap-2">
      <AppButton label="Cancel" variant="ghost" size="sm" testID={props.testID ? `${props.testID}-cancel` : undefined} onPress={props.onCancel} />
      <View class="relative">
        <AppButton
          label={props.saveLabel ?? "Save changes"}
          variant="primary"
          size="sm"
          disabled={props.saveDisabled}
          testID={props.testID ? `${props.testID}-save` : undefined}
          onPress={props.onSave}
        />
        <If when={props.saveDisabled && props.onSaveDisabledPress}>
          <PressCard
            label="Show what is missing"
            testID={props.testID ? `${props.testID}-save-disabled` : undefined}
            onPress={props.onSaveDisabledPress}
            class="absolute inset-0 rounded-none border-transparent bg-transparent px-0 py-0"
          />
        </If>
      </View>
    </View>
  );
}
