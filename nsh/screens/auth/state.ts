// The state of the account gate, first-run setup and the sign-in screen (old BirApp gate*, setup, signIn, the OTP states and
// their actions in app/main.js), one owner: this module. The frame's session (who is signed in, locked or not) is
// shell/app.ts; these screens only change it through app.startSession, app.finishUnlock and app.setSetup.
import { batch, signal } from "nsh";
import { errorText } from "../../lib/errors";
import { app, go, store, toast, type Session } from "../../shell";
import { dismissWaitingNotice } from "../settings/cloud";
import { deviceCopy, loginCopy } from "../../ui/look";
import { codeLengthError, firstOwnerTaxpayer, signInTarget, wrongCode } from "./logic";

// ---------------------------------------------------------------- sign-in

const tin = signal("");
const method = signal<"pin" | "totp">("pin");
const forgot = signal(false);
const busy = signal(false);
const error = signal<string | null>(null);
const tpPin = signal("");
const tpTotp = signal("");
const adminPin = signal("");
const adminTotp = signal("");
const recovery = signal("");

export const CLIENT_ENTRY_OWNER_PROOF = "This page is only for client sign-in. Use Back to owner PIN.";

function clearCodes(): void {
  batch(() => {
    for (const s of [tpPin, tpTotp, adminPin, adminTotp, recovery]) s.set("");
  });
}

function fail(message: string): void {
  batch(() => {
    error.set(message);
    clearCodes();
  });
}

/** Signed in: the frame takes over; the screen is left clean for the next lock. */
function begin(session: Session): boolean {
  // Start first, clear after: a refused start keeps the typed TIN, so "Try again" is the PIN
  // again rather than retyping everything. The codes still go: a fresh try types them fresh.
  if (!app.startSession(session, session.kind === "taxpayer")) {
    // The refusal replaces whatever the card was saying: a stale error would hide it.
    error.set(null);
    clearCodes();
    return false;
  }
  batch(() => {
    error.set(null);
    forgot.set(false);
    method.set("pin");
    tin.set("");
    clearCodes();
  });
  return true;
}

function target() {
  // The help-desk admin root is a public constant, not an owner fact a client
  // session can learn anything from; the host still decides whether the PIN is right.
  return signInTarget(tin(), app.authState().admin_root ?? "000000000");
}

/** The switch's live host value, read at the decision itself. False when it cannot be read: client sign-in fails closed. */
function clientHandoffNow(): boolean {
  try {
    return store.call("client_handoff_state").enabled;
  } catch {
    return false;
  }
}

/** Client entry waits while a reset proof is still owed its new PIN. */
function ownerResetPendingNow(): boolean {
  try {
    return store.call("owner_lock_state").reset_waiting === true;
  } catch {
    return false;
  }
}

/** TIN plus that account's own PIN or authenticator code. */
function submitSignIn(): void {
  dismissWaitingNotice();
  const t = target();
  if ("error" in t) return fail(t.error);
  if (t.admin && app.clientSignInEntry()) return fail(CLIENT_ENTRY_OWNER_PROOF);
  if (!t.admin && !clientHandoffNow()) return fail("Client sign-in is off.");
  if (ownerResetPendingNow()) return fail("The owner is setting a new PIN. Try again after that.");
  const totp = method() === "totp";
  const code = totp ? tpTotp() : tpPin();
  const short = codeLengthError(totp, code);
  if (short) return fail(short);
  let ok = false;
  try {
    if (t.admin) ok = totp ? store.call("verify_admin_totp", code) : store.call("verify_admin_pin", code);
    else ok = totp ? store.call("sign_in_taxpayer_totp", t.root, code) : store.call("sign_in_taxpayer_pin", t.root, code);
  } catch (e) {
    const message = errorText(e);
    if (!t.admin && message.startsWith("No taxpayer with TIN ")) {
      return fail(deviceCopy("No taxpayer has that TIN on this computer."));
    }
    // Too many wrong tries (the host's limiter), or the check itself failed: say which.
    return fail(message);
  }
  if (!ok) {
    // The lock page gets no per-TIN credential answer while the room is locked.
    // A refusal is therefore the plain wrong-code line, never a guessed "no PIN".
    return fail(wrongCode(totp, false));
  }
  begin(t.admin ? { kind: "admin" } : { kind: "taxpayer", root: t.root });
}

/** "Forgot PIN? Ask the admin": the admin's code opens the taxpayer typed above. */
function submitOverride(): void {
  const t = target();
  if ("error" in t) return fail(t.error);
  if (!t.admin && !clientHandoffNow()) return fail("Client sign-in is off.");
  if (t.admin) {
    return fail(loginCopy(app.authState().mac_login_available ? "That is the admin's TIN. Use the recovery key or your Mac login below." : "That is the admin's TIN. Use the recovery key below."));
  }
  const a = app.authState();
  let opened = false;
  try {
    if (a.has_admin_pin && adminPin().length === 4) {
      opened = store.call("open_taxpayer_with_admin_pin", t.root, adminPin());
    }
    if (!opened && a.has_admin_totp && adminTotp().length === 6) {
      opened = store.call("open_taxpayer_with_admin_totp", t.root, adminTotp());
    }
  } catch (e) {
    return fail(errorText(e));
  }
  if (!opened) return fail("Wrong admin PIN or code. Try again.");
  // The host has already written the client sign-in record. The toast belongs to a started session only.
  if (begin({ kind: "taxpayer", root: t.root })) {
    toast("Opened by the admin. Set a new PIN in Settings.", "lock");
  }
}

function recoveredAdmin(message: string): void {
  begin({ kind: "admin" });
  go("settings");
  toast(message, "lock");
}

/** The admin's one-time recovery key: signs the admin in, then a new PIN is set in Settings. */
function submitRecoveryKey(): void {
  if (app.clientSignInEntry()) return fail(CLIENT_ENTRY_OWNER_PROOF);
  const key = recovery().trim();
  if (!key) return fail("Type the recovery key you wrote down when the admin PIN was set.");
  let ok = false;
  try {
    ok = store.write("use_recovery_key", key);
  } catch (e) {
    return fail(errorText(e));
  }
  if (!ok) return fail("That recovery key does not match. Check it and try again.");
  recoveredAdmin("Recovery key used. It works only once: set a new admin PIN and make a new key.");
}

/** Last resort: whoever can log in to this Mac can reset the admin PIN. The OS prompt runs off the engine thread. */
async function submitMacLogin(): Promise<void> {
  if (app.clientSignInEntry()) return fail(CLIENT_ENTRY_OWNER_PROOF);
  if (busy()) return;
  batch(() => {
    busy.set(true);
    error.set(null);
  });
  const clientBefore = app.session().kind === "taxpayer";
  let ok = false;
  let why: string | null = null;
  try {
    ok = await store.call("mac_login", "reset the Buwiz Forms admin PIN");
  } catch (e) {
    why = errorText(e);
  }
  busy.set(false);
  if (!ok) {
    // In a client session a correct device login ends that session but stays locked. The host
    // still answers false; the owner facts becoming readable is what distinguishes it from a miss.
    if (clientBefore) {
      let ownerFactsVisible = false;
      try {
        const state = store.call("auth_state");
        ownerFactsVisible =
          state.mode !== null ||
          state.admin_root !== null ||
          state.has_admin_pin === true ||
          state.has_admin_totp === true;
      } catch {
        ownerFactsVisible = false;
      }
      if (ownerFactsVisible) {
        app.endSession(undefined, true);
        return fail(loginCopy("Client sign-in ended. Use the owner PIN, recovery key, or Mac login again."));
      }
    }
    return fail(why || loginCopy("Mac login was cancelled or did not match."));
  }
  recoveredAdmin(loginCopy("Signed in with your Mac login. Set a new admin PIN now."));
}

/** The admin has no code, so there is nothing to sign in with: the owner is at the keyboard. */
function openWithoutSignIn(): void {
  // The host's own "no code" (asked now), never the cached read whose fallback is "no code" too.
  if (app.ownerLockApplies() || app.adminCodeNow() !== false) return;
  begin({ kind: "open" });
}

function toggleMethod(): void {
  batch(() => {
    method.set(method() === "totp" ? "pin" : "totp");
    error.set(null);
    clearCodes();
  });
}

function toggleForgot(): void {
  batch(() => {
    forgot.set(!forgot());
    error.set(null);
    clearCodes();
  });
}

// ---------------------------------------------------------------- first launch

const setupPin = signal("");
const setupKey = signal<string | null>(null);
let chosenHelpdeskPin: string | null = null;

/** First-run setup is owner data while the owner gate is up: its actions never write, navigate or start there. */
function ownerGateBlocksSetup(): boolean {
  return !app.ownerProven();
}

/** "Just me or my business": the owner's taxpayer becomes the admin account; with none yet it is typed first. */
function chooseSolo(): void {
  if (ownerGateBlocksSetup()) return;
  const first = firstOwnerTaxpayer(store.taxpayers());
  if (first) {
    try {
      store.write("setup_solo", first.tin_root);
    } catch (e) {
      toast(errorText(e), "triangle-alert");
    }
    return;
  }
  // No taxpayer yet: New taxpayer, with no chrome; Create finishes the setup (SoloTaxpayer watches for it).
  go("new_taxpayer");
  app.setSetup("solo", "choose");
}

/** The New taxpayer page was left during first launch: back to the choice. */
function cancelSetup(): void {
  if (ownerGateBlocksSetup()) return;
  batch(() => {
    error.set(null);
    app.setSetup(null, "choose");
  });
}

/** The first taxpayer exists and first launch chose "solo": it is the owner, the admin. */
function finishSoloSetup(root: string): void {
  if (ownerGateBlocksSetup() || app.setup().pending !== "solo") return;
  try {
    store.write("setup_solo", root);
  } catch (e) {
    toast(errorText(e), "triangle-alert");
  }
  app.setSetup(null, "choose");
}

/** "I help other taxpayers": choose the admin PIN, then the recovery key is shown once. */
function chooseHelpdesk(): void {
  if (ownerGateBlocksSetup()) return;
  batch(() => {
    setupPin.set("");
    error.set(null);
    app.setSetup(null, "helpdesk-pin");
  });
}

function submitHelpdeskPin(): void {
  if (ownerGateBlocksSetup()) return;
  const pin = setupPin();
  if (pin.length !== 4) return fail("Type all 4 digits of the admin PIN.");
  try {
    // Back from the recovery key returns here to correct the PIN. The help desk is already written then, so this updates it
    // and goes forward to the same key rather than starting the setup again.
    if (setupKey() !== null) {
      if (chosenHelpdeskPin !== pin) {
        store.write("set_admin_pin", pin);
        chosenHelpdeskPin = pin;
      }
      batch(() => {
        error.set(null);
        app.setSetup("helpdesk", "helpdesk-key");
      });
      return;
    }
    const key = store.write("setup_helpdesk", pin).recovery_key;
    chosenHelpdeskPin = pin;
    batch(() => {
      setupKey.set(key);
      error.set(null);
      app.setSetup("helpdesk", "helpdesk-key");
    });
  } catch (e) {
    error.set(errorText(e));
  }
}

/**
 * Android's Back in first-run setup: the PIN page returns to the choice until its setup is written; the recovery-key page
 * returns to the PIN. Once the key exists there is no way back to the choice (the help desk is already written), so Back on
 * the PIN page then only keeps the key page's way forward from leaving the app. `"helpdesk"` is pending until the key is
 * written down, which keeps the frame hidden behind these pages.
 */
function back(): boolean {
  if (ownerGateBlocksSetup()) return true;
  const step = app.setup().step;
  if (step === "helpdesk-pin") {
    if (app.setup().pending === "helpdesk") return true;
    cancelSetup();
    return true;
  }
  if (step === "helpdesk-key") {
    app.setSetup("helpdesk", "helpdesk-pin");
    return true;
  }
  return false;
}

/** The recovery key was written down: the admin starts on an empty Home. */
function finishHelpdeskSetup(): void {
  // Only the key screen right after choosing the PIN signs the admin in, and never while the owner gate is up.
  if (ownerGateBlocksSetup() || app.setup().step !== "helpdesk-key") return;
  batch(() => {
    setupKey.set(null);
    setupPin.set("");
    chosenHelpdeskPin = null;
    app.setSetup(null, "choose");
  });
  begin({ kind: "admin" });
}

// ---------------------------------------------------------------- the dev start route

/**
 * Steps of BIR_SHELL_START for these screens (old runAccessStep): "setup=solo|helpdesk", "setuppin=<pin>", "keydone", "lock",
 * "tin=<root>", "forgot", "signin=<root>:<pin>", "override=<admin pin>", "recover=<key>". Each types into the same boxes a person
 * does and presses the same button: every code is still checked by the host. The route is read only in a test environment
 * (shell/app.ts boot), and nothing here logs a PIN, a code or the recovery key: the screen shows the key once, as for a person.
 */
function accessStep(key: string, value: string): void {
  const [a, b = ""] = value.split(":");
  if (key === "setup") return a === "solo" ? chooseSolo() : chooseHelpdesk();
  if (key === "setuppin") {
    setupPin.set(a);
    return submitHelpdeskPin();
  }
  if (key === "keydone") return finishHelpdeskSetup();
  if (key === "lock") return app.lockApp();
  if (key === "tin") return tin.set(a);
  if (key === "forgot") return toggleForgot();
  if (key === "signin") {
    tin.set(a);
    tpPin.set(b);
    return submitSignIn();
  }
  if (key === "override") {
    adminPin.set(a);
    return submitOverride();
  }
  if (key === "recover") {
    recovery.set(value);
    return submitRecoveryKey();
  }
}
app.setAccessSteps(accessStep);

// ---------------------------------------------------------------- the handle

const ro = <T,>(s: () => T) => () => s();

/** What the auth screens read (accessors) and do (actions). */
export const auth = {
  tin: ro(tin),
  method: ro(method),
  forgot: ro(forgot),
  busy: ro(busy),
  error: ro(error),
  tpPin: ro(tpPin),
  tpTotp: ro(tpTotp),
  adminPin: ro(adminPin),
  adminTotp: ro(adminTotp),
  recovery: ro(recovery),
  setupPin: ro(setupPin),
  setupKey: ro(setupKey),
  /** The TIN as typed: up to 9 digits; typing clears the error (the cells below depend on whose TIN it is). */
  setTin(digits: string): void {
    batch(() => {
      tin.set(digits);
      tin.set(digits.slice(0, 9));
      error.set(null);
    });
  },
  setTpPin: (v: string) => tpPin.set(v),
  setTpTotp: (v: string) => tpTotp.set(v),
  setAdminPin: (v: string) => adminPin.set(v),
  setAdminTotp: (v: string) => adminTotp.set(v),
  setRecovery: (v: string) => recovery.set(v),
  setSetupPin: (v: string) => setupPin.set(v),
  submitSignIn,
  submitOverride,
  submitRecoveryKey,
  submitMacLogin,
  openWithoutSignIn,
  toggleMethod,
  toggleForgot,
  chooseSolo,
  cancelSetup,
  back,
  finishSoloSetup,
  chooseHelpdesk,
  submitHelpdeskPin,
  finishHelpdeskSetup,
  accessStep,
};
