// Mail's state: whose box, which branch and letter are on screen, the search, and the letters' texts as they come. One for the app, for both
// looks: a window made narrow keeps its letter. It belongs to one session and goes with it (app.onSessionChange).
import { batch, Clipboard, computed, effect, lifecycle, signal, untracked, type ViewRef } from "nsh";
import { bir, type MailLetterText, type ReturnRow, type TinStatusRow } from "../../bir";
import { errorText } from "../../lib/errors";
import { app, openReturn, ownScreens, store, type ViewParams } from "../../shell";
import { MAIL_KEYS } from "../../shell/store";
import { openAction } from "../taxpayer/TinChip";
import { refreshTins, tinsList } from "../taxpayer/tins";
import {
  type Box, boxesOf, firstToOpen, newByBox, newFirst, nextAfter, noBoxLine, returnsByLetter, type Row, rowsOf, shownRows, waitingOf, type WaitingRow,
} from "./model";

/** How many letters a list draws before "Older letters". */
export const PAGE = 100;
/** More TINs than this and there is a field to find one. */
export const MANY_TINS = 6;

/** The TIN on screen by its nine digits; null: all of them together. */
const root = signal<string | null>(null);
const branchPick = signal<string | null>(null);
const letterId = signal<string | null>(null);
/** The letter's own words are open (the computer's "See the original", the phone's "Original"). */
const original = signal(false);
/** The computer's strip: only the returns without a letter. */
const waitingOnly = signal(false);
const query = signal("");
/** The phone's search field is open. */
const searching = signal(false);
const drawn = signal(PAGE);
/** A visit whose first letter has not opened by itself yet (a computer only). */
const firstDue = signal(false);
/** The phone's cards in the order this visit began with: reading a letter moves none. */
const order = signal<readonly string[]>([]);
const checking = signal(false);
const printing = signal(false);

/** A letter's own words: on the way, here, or why they are not. */
export type LetterText = { at: "loading" } | { at: "ready"; text: MailLetterText } | { at: "failed"; line: string };
const texts = signal<ReadonlyMap<string, LetterText>>(new Map());
const fetching = new Map<string, Promise<MailLetterText | null>>();
/** Moves with the session: an answer for the one before is dropped. */
let session = 0;
/** The params of the visit: Back hands the same ones over, and the page is then as it was left. */
let visit: ViewParams | null = null;

// ---------------------------------------------------------------- what is read

const tinRows = (): TinStatusRow[] => tinsList()?.rows ?? [];
const boxes = computed<Box[]>(() => boxesOf(store.mailState(), app.taxpayers(), tinRows()));
const rows = computed<Row[]>(() => rowsOf(store.mailLetters(), boxes()));
const waitingRows = computed<WaitingRow[]>(() => waitingOf(store.mailWaiting(), boxes()));
const fresh = computed(() => newByBox(rows()));

/** The box on screen; null while every TIN is. With one TIN it is always that one. */
const box = computed<Box | null>(() => (boxes().length === 1 ? boxes()[0] : (boxes().find((b) => b.root === root()) ?? null)));
/** The branch on screen; null is all of them. A TIN with one branch has no choice. */
const branch = computed<string | null>(() => {
  const list = box()?.branches ?? [];
  return list.length > 1 && list.some((b) => b.code === branchPick()) ? branchPick() : null;
});
/** The computer's field stands where there are many TINs and all of them show; it finds a taxpayer's letters. */
const canFind = computed(() => box() === null && boxes().length > MANY_TINS);
const asked = (): string => (app.layout.narrow() ? (searching() ? query() : "") : canFind() ? query() : "");
const by = () => ({ root: box()?.root ?? null, branch: branch(), query: asked(), ownerOnly: !app.layout.narrow() });
const shown = computed<Row[]>(() => shownRows(rows(), by()));
const waiting = computed<WaitingRow[]>(() => shownRows(waitingRows(), by()));

const open = computed<Row | null>(() => rows().find((r) => r.id === letterId()) ?? null);
const returns = computed(() => returnsByLetter(store.returns("filed")));

/** The phone's cards: every TIN together first, then the TINs in this visit's order; one TIN is one card. */
const cards = computed<(Box | null)[]>(() => {
  const list = boxes();
  if (list.length <= 1) return list;
  const kept = order();
  const first = newFirst(list, untracked(fresh));
  const places = [...kept.filter((r) => first.includes(r)), ...first.filter((r) => !kept.includes(r))];
  return [null, ...places.map((r) => list.find((b) => b.root === r) as Box)];
});

/** What stands where the letters would, when there are none; null when there are. */
export type Nothing =
  | { kind: "getting" }
  | { kind: "failed" }
  | { kind: "nobox"; line: string }
  | { kind: "lock"; box: Box }
  | { kind: "nomatch" }
  | { kind: "empty" };

const nothing = computed<Nothing | null>(() => {
  const at = box();
  if (at?.lock) return { kind: "lock", box: at };
  if (shown().length > 0) return null;
  if (asked().trim() && rows().length > 0) return { kind: "nomatch" };
  // Not every box has been read through once: the letters of the one on screen may be on their way.
  const state = store.mailState();
  if (!state.ready) return { kind: state.stale ? "failed" : "getting" };
  // No TIN at all, or every one of them still waits for its box.
  return boxes().every((b) => b.lock !== null) ? { kind: "nobox", line: noBoxLine(tinRows()) } : { kind: "empty" };
});

/** The last try for new letters failed, and what stands where the letters would does not say so by itself. */
const stale = computed(() => {
  const kind = nothing()?.kind;
  return store.mailState().stale && kind !== "failed" && kind !== "lock";
});

// ---------------------------------------------------------------- moving

/** Another box, or all of them: no branch, no letter, the top of the list. The phone keeps its search while cards are swiped. */
function showBox(next: string | null, code: string | null = null): void {
  batch(() => {
    root.set(next);
    branchPick.set(code);
    letterId.set(null);
    waitingOnly.set(false);
    drawn.set(PAGE);
    if (!app.layout.narrow()) query.set("");
  });
}

/** One branch of the box, or all of them. On a computer a named branch is the app's too, as in its Taxpayer panel. */
function showBranch(code: string | null): void {
  batch(() => {
    branchPick.set(code);
    letterId.set(null);
    waitingOnly.set(false);
    drawn.set(PAGE);
  });
  const own = app.taxpayer();
  if (code !== null && !app.layout.narrow() && own?.tin_root === box()?.root && own?.branches.some((b) => b.code === code)) app.selectBranch(code);
}

function closeSearch(): void {
  batch(() => {
    searching.set(false);
    query.set("");
  });
}

const letterOf = (id: string) => untracked(rows).find((r) => r.id === id)?.letter;

function markRead(id: string): void {
  if (!letterOf(id)?.is_new) return;
  try {
    store.writeFor(MAIL_KEYS, "mark_mail_read", [id]);
  } catch {
    // The store logged it; the letter stays new.
  }
}

/**
 * A letter the person opens, or the first one of a computer's visit. Its own words are fetched with it, so that they are here without a
 * connection later; once they are, the letter is read (fetchText): at once for one that is kept here. One that cannot be opened now stays new.
 */
function openLetter(id: string): void {
  batch(() => {
    letterId.set(id);
    original.set(false);
    firstDue.set(false);
  });
  if (letterOf(id)?.text_here) markRead(id);
  void fetchText(id);
}

/**
 * A visit begins. Back to a visit finds it as it was; a new one starts on every TIN together (or the one TIN there is), or on the letter it
 * was opened for.
 */
function arrive(params: ViewParams): void {
  if (params === visit) return;
  visit = params;
  const letter = typeof params.letter === "string" ? params.letter : null;
  batch(() => {
    showBox(null);
    closeSearch();
    order.set(newFirst(boxes(), fresh()));
    firstDue.set(letter === null);
  });
  if (letter !== null) openLetter(letter);
}

/** On a computer the newest letter opens by itself, once a visit: at once, or when the first letters are here. On a phone none does. */
function openFirst(): void {
  effect(() => {
    if (!firstDue()) return;
    const id = firstToOpen(shown());
    const settled = store.mailState().ready;
    if (id === null && !settled) return;
    untracked(() => (id === null ? firstDue.set(false) : openLetter(id)));
  });
}

/** Mail goes along when another taxpayer or branch is opened in the app; one that has no box shows them all. */
function followTaxpayer(): void {
  let was: { root: string | null; code: string | null } | null = null;
  effect(() => {
    const now = { root: app.taxpayer()?.tin_root ?? null, code: app.branch()?.code ?? null };
    const before = was;
    was = now;
    if (before === null || (before.root === now.root && before.code === now.code)) return;
    untracked(() => {
      const target = boxes().find((b) => b.root === now.root) ?? null;
      showBox(target?.root ?? null, target !== null && before.root === now.root ? now.code : null);
    });
  });
}

// ---------------------------------------------------------------- the host

const again = (): void => store.forgetWhere(MAIL_KEYS);

/** Asks for new letters and for the TINs' states: when Mail opens, and when the app comes back to it. A failed try says so in the page. */
async function check(): Promise<void> {
  void refreshTins(60).catch(() => {});
  try {
    await bir.check_mail();
  } catch (error) {
    store.logScreen("warn", `bir.check_mail: ${errorText(error)}`);
  }
  again();
}

function keepFresh(): void {
  effect(() => {
    if (lifecycle() === "active") untracked(() => void check());
  });
}

async function tryAgain(): Promise<void> {
  if (checking()) return;
  checking.set(true);
  try {
    await check();
  } finally {
    checking.set(false);
  }
}

function setText(id: string, value: LetterText): void {
  texts.set(new Map(untracked(texts)).set(id, value));
}

/**
 * The open letter's own words: from here, from this device or from the server; null when they cannot come now (the reason is in `textOf`).
 * With them the letter is read, whatever asked for them: the letter as it opened, "Try again", Copy, Share or Print.
 */
function fetchText(id: string): Promise<MailLetterText | null> {
  const here = untracked(texts).get(id);
  if (here?.at === "ready") return Promise.resolve(here.text);
  const running = fetching.get(id);
  if (running) return running;
  const mine = session;
  setText(id, { at: "loading" });
  const job = bir
    .open_mail_letter(id)
    .then(
      (text) => {
        if (mine !== session) return null;
        setText(id, { at: "ready", text });
        markRead(id);
        return text;
      },
      (error) => {
        if (mine === session) setText(id, { at: "failed", line: errorText(error) });
        return null;
      },
    )
    .finally(() => {
      if (mine !== session) return;
      fetching.delete(id);
      again();
    });
  fetching.set(id, job);
  return job;
}

/** Why a letter's words are not here, for a toast. */
function failedLine(id: string): string {
  const now = untracked(texts).get(id);
  return now?.at === "failed" ? now.line : "This letter cannot be opened now. Try again in a few minutes.";
}

/** The letter through the system's print window. */
async function printLetter(id: string): Promise<void> {
  if (printing()) return;
  printing.set(true);
  try {
    if ((await fetchText(id)) === null) return void app.toast(failedLine(id), "triangle-alert");
    bir.open_account_confirmation(id);
  } catch (error) {
    app.toast(errorText(error), "triangle-alert");
  } finally {
    printing.set(false);
  }
}

async function copy(text: string, done: string): Promise<void> {
  try {
    await Clipboard.writeText(text);
    app.toast(done, "copy");
  } catch (error) {
    app.toast(errorText(error), "triangle-alert");
  }
}

/** The letter's plain text and nothing else, on the clipboard. */
async function copyLetter(id: string): Promise<void> {
  const text = await fetchText(id);
  if (text === null) return void app.toast(failedLine(id), "triangle-alert");
  await copy(text.text, "Copied the letter");
}

/** The same text through the system's share sheet, which points at `anchor` on a tablet. Closing the sheet is an answer too. */
async function shareLetter(id: string, anchor: ViewRef | undefined): Promise<void> {
  const text = await fetchText(id);
  if (text === null) return void app.toast(failedLine(id), "triangle-alert");
  try {
    await ownScreens.share({ title: text.subject, text: text.text, anchor });
  } catch {
    app.toast("The letter could not be shared. Try again.", "triangle-alert");
  }
}

function goToReturn(r: ReturnRow): void {
  openReturn({ tin: r.tin, code: r.form_code, year: r.taxable_year, period: r.period, ...(r.return_key != null ? { returnKey: r.return_key } : {}) });
}

/** "Verify this TIN" and "Fix it": the TIN's page in the app, or the account site's for a TIN this device has no profile of. */
function unlock(target: Box): void {
  if (!target.lock) return;
  const own = app.taxpayers().find((t) => t.tin_root === target.root);
  const at = own?.branches.find((b) => b.code === target.lock?.branch) ?? own?.branches[0];
  if (own && at) app.openBranch(own.tin_root, at.code);
  else if (target.lock.url) openAction(target.lock.url);
}

app.onSessionChange(() => {
  session += 1;
  visit = null;
  fetching.clear();
  batch(() => {
    root.set(null);
    branchPick.set(null);
    letterId.set(null);
    original.set(false);
    waitingOnly.set(false);
    query.set("");
    searching.set(false);
    drawn.set(PAGE);
    firstDue.set(false);
    order.set([]);
    checking.set(false);
    printing.set(false);
    texts.set(new Map());
  });
});

/** What the two looks read and do. */
export const mail = {
  boxes,
  cards,
  box,
  branch,
  fresh,
  /** New letters over every TIN. */
  freshAll: (): number => [...fresh().values()].reduce((sum, n) => sum + n, 0),
  /** The letters the page shows, and how many of them it draws. */
  shown,
  drawn,
  older: (): void => drawn.set(untracked(drawn) + PAGE),
  waiting,
  waitingOnly,
  toggleWaiting: (): void =>
    batch(() => {
      waitingOnly.set(!untracked(waitingOnly));
      letterId.set(null);
    }),
  nothing,
  stale,
  canFind,
  query,
  setQuery: (text: string): void =>
    batch(() => {
      query.set(text);
      drawn.set(PAGE);
    }),
  searching,
  toggleSearch: (): void => (untracked(searching) ? closeSearch() : searching.set(true)),
  closeSearch,
  open,
  openLetter,
  closeLetter: (): void => letterId.set(null),
  next: (): string | null => nextAfter(shown(), letterId()),
  original,
  textOf: (id: string): LetterText => texts().get(id) ?? { at: "loading" },
  fetchText,
  returnOf: (id: string): ReturnRow | null => returns().get(id) ?? null,
  showBox,
  showBranch,
  arrive,
  openFirst,
  /** The phone's look: no letter opens by itself. */
  openNone: (): void => firstDue.set(false),
  followTaxpayer,
  keepFresh,
  checking,
  tryAgain,
  printing,
  printLetter,
  copyLetter,
  shareLetter,
  copyAddress: (address: string): Promise<void> => copy(address, `Copied ${address}`),
  goToReturn,
  unlock,
};
