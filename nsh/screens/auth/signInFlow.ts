// The Buwiz sign-in, drawn on the account gate only (Settings > Account's Sign in shows the gate). One owner: this module's
// signals. The gate draws its state (signInCards.tsx) and calls its actions; it keeps no copy.
//
// The flow is: the first page (the logo and "Continue with email"), the email page (one page for signing in and creating an
// account), the code page (six boxes that check by themselves), Home (or, on a first run, the app's first-run setup). The
// back control on the email and code pages, and Android's back button, step back one page (`back`). Nothing else, and nothing switches to a browser. The first
// tokens come through EmailPath (the address, then the emailed code; the host keeps the pending request, so a gate made anew,
// after a relaunch or a new engine, opens on the code page; when the code ran out meanwhile, on the email page with the address
// and why, once). TokenPath is the seam
// for a second way to the first tokens (a later change); nothing implements or draws one now. Every way ends in `approve`.
import { batch, effect, Keyboard, signal } from "nsh";
import type { CloudAccountStatus, CloudEmailCheck, CloudEmailStep } from "../../bir";
import { errorText } from "../../lib/errors";
import { app, store } from "../../shell";

/** A sentence under the email field or the code boxes. */
export interface Said {
  text: string;
  danger: boolean;
}

/**
 * The code page's request: the address, the code's length, how long the code works in all (seconds, the server's answer), and
 * when it was sent, expires, and Resend unlocks (ms, Date.now).
 */
export interface CodeRequest {
  email: string;
  length: number;
  life: number;
  sentAt: number;
  expiresAt: number;
  resendAt: number;
}

/**
 * Every state of the sign-in. `idle` is the email page before anything happened; `email` is the email page again (Change
 * email, a request that ended, a refusal) with a sentence or none;
 * `sending` is its button's request. `code` is the code page: `checking` while its request runs, `resending` while Resend's
 * does, `said` a wrong code, expiry or the like, `tooMany` when the boxes are spent until Resend. `approved` lasts no longer
 * than the screen takes to move on (Home, or the first-run setup on a first run).
 */
export type SignInState =
  | { kind: "idle" }
  | { kind: "email"; said: Said | null }
  | { kind: "sending" }
  | { kind: "code"; request: CodeRequest; checking: boolean; resending: boolean; said: Said | null; tooMany: boolean }
  | { kind: "approved"; status: CloudAccountStatus };

/** The email-and-code path: what the host's calls answer (crates/bir-app-api/src/cloud_email.rs). */
export interface EmailPath {
  start(email: string): Promise<CloudEmailStep>;
  verify(code: string): Promise<CloudEmailCheck>;
  resend(): Promise<CloudEmailStep>;
  /** The request the host keeps (from before a relaunch, or of another engine), "expired" once when its code ran out, or null.
   *  Local: never the server. */
  pending(): CloudEmailStep | null;
}

/** The email path through the host. */
export const hostEmailPath: EmailPath = {
  start: (email) => store.call("cloud_account_email_start", email) as Promise<CloudEmailStep>,
  verify: (code) => store.call("cloud_account_email_verify", code) as Promise<CloudEmailCheck>,
  resend: () => store.call("cloud_account_email_resend") as Promise<CloudEmailStep>,
  pending: () => store.call("cloud_account_email_pending") as CloudEmailStep | null,
};

/**
 * The seam for a second way to the first tokens (a later change: a sign-in in the browser that comes back by itself, with no
 * code). It answers once the host has saved them; `signInWith` then ends it as the email path ends. Nothing implements or draws
 * one in this version.
 */
export interface TokenPath {
  obtain(): Promise<{ outcome: "approved" | "cancelled" | "expired"; status: CloudAccountStatus }>;
  cancel(): void;
}

const state = signal<SignInState>({ kind: "idle" });
/**
 * The email page was opened ("Continue with email", Change email, or a code page shown): it shows rather than the first page
 * whenever the code page does not. Back on the email page closes it; sign-out (reset) too.
 */
const emailOpen = signal(false);
/** The address as typed on the email page (kept for Change email). */
const emailText = signal("");
/** The code as typed in the boxes. */
const codeText = signal("");
/** The clock the code page counts down by (ms), moved each second while the code page shows. */
const now = signal(Date.now());
/** Each request is a new run; an answer of an older run (after Change email, a reset) changes nothing. */
let run = 0;
let email: EmailPath = hostEmailPath;
/**
 * The code page last shown, kept while the email page is up again (Change email): the same address continues on it, with no
 * request and no new mail. Replaced once a new request is accepted (the host replaces its own then); gone on success, an ended
 * request and sign-out (reset).
 */
let held: { request: CodeRequest; tooMany: boolean } | null = null;
let ticker: ReturnType<typeof setInterval> | null = null;
/** Change email was pressed: the email page, when it shows, takes the focus with its whole address selected (once). */
const reselect = signal(false);
const approvedHooks: ((status: CloudAccountStatus) => void)[] = [];

/** The state, with the code page's clock running only while it shows. */
function setState(next: SignInState): void {
  if (next.kind === "code") {
    held = { request: next.request, tooMany: next.tooMany };
    emailOpen.set(true);
  }
  else if (next.kind === "approved" || next.kind === "idle") held = null;
  state.set(next);
  if (next.kind === "code") now.set(Date.now());
  if (next.kind === "code" && !ticker) {
    ticker = setInterval(() => now.set(Date.now()), 1000);
  } else if (next.kind !== "code" && ticker) {
    clearInterval(ticker);
    ticker = null;
  }
}

/**
 * Signed in: the keyboard goes down (the code page's number pad would stay up over Home or the first-run question, as the
 * field that had it goes), the session opens (the gate goes Home) and whoever listens hears the account.
 */
function approve(status: CloudAccountStatus): void {
  Keyboard.dismiss();
  setState({ kind: "approved", status });
  for (const hook of approvedHooks) hook(status);
}

/** The seam's end (see TokenPath): another way's tokens open the session as the email path's do. */
async function signInWith(path: TokenPath): Promise<SignInState> {
  const mine = ++run;
  const got = await path.obtain();
  if (mine !== run) return state();
  if (got.outcome === "approved" && (await app.finishUnlock())) approve(got.status);
  else setState({ kind: "email", said: got.outcome === "expired" ? { text: "The sign-in expired. Try again.", danger: false } : null });
  return state();
}

/** Why the address as typed is not worth a request, or null. The server has the last word (`invalid_email`). */
export function emailProblem(text: string): string | null {
  const t = text.trim();
  if (!t) return "Enter your email address.";
  const at = t.indexOf("@");
  const domain = t.slice(at + 1);
  if (at < 1 || t.includes(" ") || domain.includes("@") || !domain.includes(".") || domain.startsWith(".") || domain.endsWith(".")) {
    return "That email address does not look right. Check it and try again.";
  }
  return null;
}

/** The code page's request from a host answer, counted from now. */
function requestFrom(step: CloudEmailStep): CodeRequest {
  const at = Date.now();
  const expiresAt = at + step.expires_in * 1000;
  return {
    email: step.email,
    length: step.code_length || 6,
    life: step.code_life,
    sentAt: expiresAt - step.code_life * 1000,
    expiresAt,
    resendAt: at + step.resend_in * 1000,
  };
}

function codePage(request: CodeRequest, said: Said | null = null, tooMany = false): SignInState {
  return { kind: "code", request, checking: false, resending: false, said, tooMany };
}

/** The same address, as a person types it again: trimmed, any case. */
export function sameAddress(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase();
}

const TOO_MANY = "Too many wrong codes. Send a new code to try again.";
const EXPIRED = "This code has expired. Send a new code to try again.";
const NO_EMAIL_YET = "No email yet? Check your spam or junk folder.";
const RAN_OUT = "Your code has expired. Continue to get a new one.";
/** How long after a code was sent the code page says where its mail may be (ms). */
const NO_EMAIL_AFTER = 30_000;

/**
 * Continue on the email page. The address of the code page left with Change email, while its code still works: that code page
 * again, its countdown going on, nothing sent. Any other address: a code is sent and the code page opens (the request before
 * it is then gone for good, here and in the host), or the page says why not and stays (the request before it is kept).
 */
async function sendCode(): Promise<void> {
  const current = state().kind;
  if (current === "sending" || current === "code") return;
  const problem = emailProblem(emailText());
  if (problem) return setState({ kind: "email", said: { text: problem, danger: true } });
  const kept = held;
  if (kept && sameAddress(kept.request.email, emailText()) && Date.now() < kept.request.expiresAt) {
    batch(() => {
      codeText.set("");
      app.setGateError(null);
      setState(codePage(kept.request, kept.tooMany ? { text: TOO_MANY, danger: true } : null, kept.tooMany));
    });
    return;
  }
  const mine = ++run;
  batch(() => {
    setState({ kind: "sending" });
    app.setGateError(null);
  });
  try {
    const step = await email.start(emailText().trim());
    if (mine !== run) return;
    if (step.step === "code") {
      codeText.set("");
      setState(codePage(requestFrom(step)));
    } else setState({ kind: "email", said: { text: step.message ?? "Sign-in is not available right now. Try again in a few minutes.", danger: true } });
  } catch (error) {
    if (mine === run) setState({ kind: "email", said: { text: errorText(error), danger: true } });
  }
}

/** The code as typed; the last box checks it by itself. */
function typeCode(digits: string): void {
  codeText.set(digits);
  const page = state();
  if (page.kind === "code" && page.said && digits.length > 0) setState({ ...page, said: page.tooMany ? page.said : null });
}

/**
 * The sixth digit (typed, pasted or autofilled): the code is checked once ("Checking…" while its request runs, the boxes
 * locked, a second call ignored). Accepted: Home at once.
 */
async function checkCode(digits: string): Promise<void> {
  const current = state();
  if (current.kind !== "code" || current.checking || current.tooMany || digits.length !== current.request.length) return;
  const mine = run;
  codeText.set(digits);
  setState({ ...current, checking: true, said: null });
  try {
    const checked = await email.verify(digits);
    if (mine !== run) return;
    const page = state();
    if (page.kind !== "code") return;
    const said = (fallback: string): Said => ({ text: checked.message ?? fallback, danger: true });
    if (checked.outcome === "approved") {
      if (await app.finishUnlock()) approve(checked.status);
      else setState({ kind: "email", said: { text: app.gateError() ?? "The sign-in could not be opened. Try again.", danger: true } });
      return;
    }
    if (checked.outcome === "restart") {
      held = null;
      setState({ kind: "email", said: said("This sign-in request has ended. Start again.") });
      return;
    }
    // An answer the server never gave (no connection, a challenge page, the outer limit) keeps what was typed. A wait (the
    // network's limit on code checks, a busy server) spent no try: the boxes clear so the same code, typed again after the
    // wait, is checked again on the same request.
    if (checked.outcome !== "error") codeText.set("");
    if (checked.outcome === "expired") {
      const at = Date.now();
      const request = { ...page.request, expiresAt: Math.min(page.request.expiresAt, at), resendAt: Math.min(page.request.resendAt, at) };
      setState(codePage(request, said(EXPIRED)));
    } else if (checked.outcome === "too-many") setState(codePage(page.request, said(TOO_MANY), true));
    else if (checked.outcome === "wait") setState(codePage(page.request, said("Sign-in is busy right now. Try again in a moment.")));
    else setState(codePage(page.request, said(checked.outcome === "wrong" ? "That code is not right. Try again." : "No connection. Check your internet and try again.")));
  } catch (error) {
    const page = state();
    if (mine === run && page.kind === "code") setState(codePage(page.request, { text: errorText(error), danger: true }, page.tooMany));
  }
}

/** Resend, once the code has expired: a new code for the same request, the countdown again. */
async function resendCode(): Promise<void> {
  const current = state();
  if (current.kind !== "code" || current.resending || current.checking || now() < current.request.resendAt) return;
  const mine = run;
  setState({ ...current, resending: true });
  try {
    const step = await email.resend();
    if (mine !== run) return;
    if (step.step === "code") {
      codeText.set("");
      setState(codePage(requestFrom(step), { text: `We sent a new code to ${step.email}.`, danger: false }));
    } else if (step.step === "restart") {
      held = null;
      setState({ kind: "email", said: { text: step.message ?? "This sign-in request has ended. Start again.", danger: true } });
    }
    else {
      const page = state();
      if (page.kind !== "code") return;
      const resendAt = step.resend_in > 0 ? Date.now() + step.resend_in * 1000 : page.request.resendAt;
      setState(codePage({ ...page.request, resendAt }, { text: step.message ?? "No connection. Check your internet and try again.", danger: true }, page.tooMany));
    }
  } catch (error) {
    const page = state();
    if (mine === run && page.kind === "code") setState(codePage(page.request, { text: errorText(error), danger: true }, page.tooMany));
  }
}

/**
 * "Send a new code", after too many wrong tries: the old code is dead, so a new request for the same address starts at once (no
 * countdown to wait for) and a fresh code page opens; a refusal is said on the page.
 */
async function newCode(): Promise<void> {
  const current = state();
  if (current.kind !== "code" || !current.tooMany || current.resending) return;
  const mine = ++run;
  setState({ ...current, resending: true });
  try {
    const step = await email.start(current.request.email);
    if (mine !== run) return;
    if (step.step === "code") {
      codeText.set("");
      setState(codePage(requestFrom(step), { text: `We sent a new code to ${step.email}.`, danger: false }));
    } else setState({ ...current, resending: false, said: { text: step.message ?? "No connection. Check your internet and try again.", danger: true } });
  } catch (error) {
    if (mine === run) setState({ ...current, resending: false, said: { text: errorText(error), danger: true } });
  }
}

/**
 * Change email: the email page comes back with the address, to correct or to keep: its field has the focus with the whole
 * address selected, so what is typed replaces it (a tap places the caret instead). The request is kept (the host's and the
 * code page in `held`): the same address continues on it; a request for another address replaces it.
 */
function changeEmail(): void {
  run++;
  codeText.set("");
  reselect.set(true);
  emailOpen.set(true);
  setState({ kind: "email", said: null });
}

/** "Continue with email" on the first page: the email page. */
function openEmail(): void {
  emailOpen.set(true);
}

/**
 * One page back (the pages' back control, Android's back button): the code page goes back to the email page with the address
 * kept (Change email); the email page to the first page (its address, and the request Change email keeps, stay; a sentence
 * goes). True when it stepped back; false on the first page, where back leaves as it does elsewhere. While Continue sends,
 * it stays (the request is on its way) and says it handled the press. Signed in (`approved`) with the email page still open,
 * it closes the email page as well. Gate.tsx passes Android's button here while the gate shows; the false it gets on the
 * first page lets the press leave the app.
 */
function back(): boolean {
  const now = state();
  if (now.kind === "code") {
    changeEmail();
    return true;
  }
  if (!emailOpen()) return false;
  if (now.kind === "sending") return true;
  batch(() => {
    emailOpen.set(false);
    if (now.kind === "email") setState({ kind: "email", said: null });
  });
  return true;
}

/**
 * Whenever the gate stands at its start (made anew: a relaunch, a new engine, the flow's state dropped): a request the host
 * keeps opens the code page, with what is left of its countdowns. One whose code ran out while the app was closed opens the
 * email page instead, its address filled in, and says why; the host answers it once. A local host call; nothing reaches the
 * server.
 */
function restore(): void {
  if (state().kind !== "idle") return;
  try {
    const step = email.pending();
    if (step?.step === "code") {
      emailText.set(step.email);
      setState(codePage(requestFrom(step)));
    } else if (step?.step === "expired") {
      batch(() => {
        emailText.set(step.email);
        emailOpen.set(true);
        setState({ kind: "email", said: { text: RAN_OUT, danger: false } });
      });
    }
  } catch {
    // Nothing kept, or it cannot be read: the email page.
  }
}

/**
 * The one "get a new code" line under the boxes: "Send a new code in 4:59" while locked, "Send a new code" once the code has
 * expired (a new code for the same request) and after too many wrong tries (a new request).
 */
export function resendLabel(request: CodeRequest, at: number, tooMany = false): string {
  if (tooMany) return "Send a new code";
  const left = Math.ceil((request.resendAt - at) / 1000);
  if (left <= 0) return "Send a new code";
  return `Send a new code in ${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
}

/**
 * The code page's sentence under the boxes: what went wrong; else the expiry once the clock passes it; else, half a minute
 * after a code was sent and with nothing typed, where its mail may be; until then what the state says ("We sent a new code to
 * ...") or nothing.
 */
export function codeSaid(page: Extract<SignInState, { kind: "code" }>, at: number, typed: boolean): Said | null {
  if (page.said?.danger) return page.said;
  if (at >= page.request.expiresAt) return { text: EXPIRED, danger: true };
  if (!typed && at >= page.request.sentAt + NO_EMAIL_AFTER) return { text: NO_EMAIL_YET, danger: false };
  return page.said;
}

/** A code's time in words: "5 minutes", "1 minute", "45 seconds". Whole minutes, never more than the code has. */
export function lifeWords(seconds: number): string {
  const [count, unit] = seconds >= 60 ? [Math.floor(seconds / 60), "minute"] : [Math.max(1, Math.floor(seconds)), "second"];
  return `${count} ${unit}${count === 1 ? "" : "s"}`;
}

/** The code page's last line, the same in every state: which code works, and for how long. */
export function newestLine(request: CodeRequest): string {
  return `Only the newest code works, for ${lifeWords(request.life)}.`;
}

/** The flow's state and actions. */
export const signInFlow = {
  state: (): SignInState => state(),
  /** The email page's address and the code boxes' digits. */
  emailText: (): string => emailText(),
  setEmail: (text: string): void => {
    emailText.set(text);
    const current = state();
    if (current.kind === "email" && current.said) setState({ kind: "email", said: null });
  },
  codeText: (): string => codeText(),
  /** Whether the email page now showing comes after Change email (its field selects the address when it takes the focus). */
  reselecting: (): boolean => reselect(),
  /** The focus is the user's again after the programmatic re-edit focus ran (or a tap beat it). */
  clearReselect: (): void => {
    reselect.set(false);
  },
  now: (): number => now(),
  sendCode,
  typeCode,
  checkCode,
  resendCode,
  newCode,
  changeEmail,
  openEmail,
  back,
  /** Whether the email page was opened (pageOf). */
  emailOpen: (): boolean => emailOpen(),
  restore,
  signInWith,
  /** Hears every approval (Settings > Account shows the account). */
  onApproved: (hook: (status: CloudAccountStatus) => void): void => {
    approvedHooks.push(hook);
  },
  /** Back to the email page before anything happened, forgetting the code page kept for Change email (sign-out, a test). */
  reset: (): void => {
    run++;
    reselect.set(false);
    batch(() => {
      emailText.set("");
      codeText.set("");
      emailOpen.set(false);
      setState({ kind: "idle" });
    });
  },
  /** Another email path (a test). */
  useEmailPath: (next: EmailPath): void => {
    email = next;
  },
};

/** The email page's sentence under the field, for the state: a refusal or a bad address, or nothing. */
export function emailSaid(now: SignInState): Said | null {
  return now.kind === "email" ? now.said : null;
}

/** Which page the state draws: the code page, else the email page once it was opened, else the first page. */
export function pageOf(now: SignInState, emailOpened: boolean): "start" | "email" | "code" {
  if (now.kind === "code") return "code";
  return emailOpened ? "email" : "start";
}

// Every way the account gate comes back (the menu's Sign Out, Settings, a host commit poll or a
// server-ended session) starts the sign-in over on its first page: nothing of the last sign-in is
// left behind it. The signal watch catches routes that never call lockCloud's hook list.
effect(() => {
  if (app.cloudLocked()) signInFlow.reset();
});
app.onCloudLock(() => signInFlow.reset());
