// The app state (old app/main.js BirApp): one module, private signals, one owner per piece of state. Screens read the
// accessors and call the actions; nothing outside this file sets a signal.
//
//   navigation   route (view + params), history and forward stacks (each stop remembers the taxpayer it was left on), go() back()
//                forward() openReturn() openProfile(); every move first waits for the screens' beforeLeave hooks (3 s at most)
//   layers       overlay (palette | new), panel (profile | notifs), sidebar, the palette's query and row
//   selection    the taxpayer, branch and tax year the frame is "on" (persisted)
//   session      open | admin | taxpayer; the Buwiz account gate (cloudLocked), first-run setup and the sign-in lock
//                (appLocked) in front of the frame: screens/auth draws them, this file keeps the state
//   persistence  redesign.recent, redesign.selection, redesign.read_notifications (each suffixed @<database path>; with the path
//                unknown they are not kept at all) and redesign.prefs, in NSH Storage; the theme through bir get_setting / set_setting
//   polls        events 30 s, device filings 5 s, update status 1 s: startPolling(), owned by the root; none shows a toast while a lock is up;
//                while a return is Queued the lists are read every 3 s for about 30 s after the Queued set last changed (startQueuedWatch,
//                also in the dev environment; it and the library warm-up wait for the frame to be shown: nothing is read behind a lock)
import type { Accessor, Signal } from "nsh";
import { batch, computed, effect, host, platform, setColorScheme, signal, Storage, untracked, windowSize } from "nsh";
import { Application, isAvailable } from "nsh/desktop";
import { Door } from "ebirforms/native";
import { bir, clearRecoveredDatabaseNotice, dataChangeToken, doorStatus, recoveredDatabaseNotice, revealInFolder, setAgentAccess, shutdown, type Branch, type ReturnRow, type Taxpayer, type UpdateStatus } from "../bir";
import { shellChromeVisible } from "../lib/chrome_gate";
import { firstOwnerTaxpayer } from "../screens/auth/logic";
import { maskAccount, type LockInterface } from "../screens/auth/lockInterface";
import { answerBiometricOffer, biometricUnlockAction, proveOwnerForForgotPin } from "../screens/auth/biometricFlow";
import { migrationPage, rereadMigration, migrationPermanent, type MigrationPage } from "../screens/auth/migration";
import { loadMigrationNoteShown } from "../screens/auth/migrationNote";
import { errorText } from "../lib/errors";
import { DRY_RUN_WORD, isDryRun } from "../lib/statusWord";
import { POLL, startPolls } from "../lib/poll";
import { addRecent, bumpRecent, loadRecent, moveRecent, recentEntry, recentOpenOptions, type RecentEntry, type RecentInput } from "../lib/recent";
import type { FormTarget } from "../screens/form/FormPage";
import { bumpRoomGeneration, saveNowDetailed } from "../screens/form/session";
import { formUi } from "../screens/form/formUi";
import { bellLetters, boxesOf, letterWords, returnsByLetter, whoOf } from "../screens/mail/model";
import { BREAK } from "../theme/tokens";
import { deviceCopy, dismissToast, ICONS, toast as kitToast, type IconName, phoneLayout } from "../ui";
import { eventToast, takeFresh } from "./events";
import { agentLockActive, desktopActionLocks, lifecycleLocks, lockWithSessionReset, ownerGateForLockState, wakeLocks } from "./lockEvents";
import { lockPagesDebugCompiled } from "./lockDebug";
import { systemNotificationWithdrawals, withdrawSystemNotifications } from "./systemNotifications";
import { isViewName, ROUTES, type Route, type ViewName, type ViewParams } from "./routes";
import { allowedStart, parseStart, parseStartForm } from "./start";
import { POLL_KEYS, store, WORKER_KEYS } from "./store";
import { nextThemePreference, parseThemePreference, storedThemePreference, THEME_PREF_KEY, themePreferenceFromStart, type ThemePreference } from "./theme";

/** A dev route needs the test environment; the lock debug route additionally needs its debug-only Rust entry point. */
function devRouteAllowed(view: ViewName): boolean {
  const testEnvironment = (host.params as { testEnvironment?: boolean } | undefined)?.testEnvironment === false ? false : doorStatus().testEnvironment;
  return testEnvironment && (view !== "lockdebug" || lockPagesDebugCompiled());
}

// ---------------------------------------------------------------- types

/** Who is at the keyboard. "open": nobody signed in (the admin has no code, so the owner acts as the admin). */
export type Session = { kind: "open" } | { kind: "admin" } | { kind: "taxpayer"; root: string };
/** The right panel's two contents. */
export type PanelName = "profile" | "notifs";
/** The dialogs the frame owns. */
export type OverlayName = "palette" | "new";
/** What is kept in redesign.prefs. */
export interface Prefs {
  /** The sidebar lists the last returns opened. */
  showRecent: boolean;
  /** The form page's part navigator is compact. */
  compactFormNav: boolean;
}
/** One entry of the notifications panel: a submission, a BIR confirmation or a new letter, newest first. */
export interface Notification {
  id: string;
  title: string;
  sub: string;
  icon: IconName;
  tone: "success" | "neutral";
  /** A SQLite timestamp (UTC). */
  when: string;
  unread: boolean;
  /** The letter it tells of: Mail opens it. */
  letter?: string;
}
/** What openReturn takes: the return's identity, and how the form page should open it. */
export interface OpenReturnOptions {
  /** The branch TIN as host functions take it (14 digits, no dashes). */
  tin: string;
  code: string;
  year: number;
  /** Month, quarter, or 0 for an annual return. */
  period: number;
  /** The stored return's exact key (a transaction's MMDD, 2553's quarter); text from an older Recent entry is read as a number. */
  returnKey?: number | string | null;
  /** Default "return"; "sample" for a Form library sample (never a recent return). */
  mode?: FormTarget["mode"];
  snapshotId?: number;
  newKey?: number | null;
  newKeyFrom?: string | null;
  /** sample: New return's answer the form opens with (see startReturn). */
  start?: FormTarget["start"];
  /** Parts open when the page first mounts (test/dev opens use this for a deep box). */
  openParts?: number[];
}

const KEYS = {
  recent: "redesign.recent",
  selection: "redesign.selection",
  read: "redesign.read_notifications",
  prefs: "redesign.prefs",
} as const;

/** Why nothing can be opened yet. */
export const FRESH_HINT = "Add a taxpayer first, then open a form for them.";

/**
 * First-run setup ("Who will use Buwiz Forms on this device?") stands in front of the frame while the database has no access
 * mode. The shipped app turns it on (App.tsx: Shell's `firstRun`); the test fixtures leave it off, so their fresh databases
 * open straight into the frame as before (screens/auth's fixture turns it on).
 */
const FIRST_RUN_GATE = signal(false);

// ---------------------------------------------------------------- private state

/** The taxpayer, branch and year the frame is on. */
interface Selection {
  root: string | null;
  code: string | null;
  year: number | null;
}
/** A place in the history: the route, and the selection the frame had when the person left it. */
interface Stop {
  route: Route;
  sel: Selection;
}

const booted = signal(false);
const route = signal<Route>({ view: "home", params: {}, seq: 0 });
const history = signal<Stop[]>([]);
const forward = signal<Stop[]>([]);
let seq = 0;

const sidebarOpen = signal(true);
const panel = signal<PanelName | null>(null);
const lastPanel = signal<PanelName>("profile");
const overlay = signal<OverlayName | null>(null);
/** What New return holds. saved: the return already saved for the date, on a form that takes another for the same day. */
interface NewReturnDraft {
  code: string | null;
  period: number | null;
  date: string;
  refused: string;
  saved: OpenReturnOptions | null;
}
const NEW_RETURN: NewReturnDraft = { code: null, period: null, date: "", refused: "", saved: null };
const newReturn = signal<NewReturnDraft>(NEW_RETURN);
const paletteQuery = signal("");
const paletteIndex = signal(0);

const selRoot = signal<string | null>(null);
const selCode = signal<string | null>(null);
const selYear = signal<number | null>(null);
const recent = signal<RecentEntry[]>([]);
const readIds = signal<ReadonlySet<string>>(new Set());
let knownEvents = new Set<string>();
const prefs = signal<Prefs>({ showRecent: true, compactFormNav: false });
const themePref = signal<ThemePreference>("system");

const session = signal<Session>({ kind: "open" });
const appLocked = signal(false);
const cloudLocked = signal(false);
let cloudSessionOpened = false;
let cloudNoticesWithdrawn = false;

function unlockCloudGate(): void {
  cloudSessionOpened = true;
  cloudNoticesWithdrawn = false;
  cloudLocked.set(false);
}

function lockCloudGate(): void {
  if (cloudSessionOpened && !cloudNoticesWithdrawn) {
    cloudNoticesWithdrawn = true;
    withdrawSystemNotifications();
  }
  cloudLocked.set(true);
}

/** The account room's own gate: checking (fail closed), open, the PIN lock, or the first PIN still to set. */
type OwnerGate = "checking" | "open" | "locked" | "set" | "offer" | "prove";
const ownerGate = signal<OwnerGate>("checking");
/** The open database is an account room (never a legacy/test single-room database). */
const ownerLockApplies = signal(false);
/** True only while the sign-in page entered through the owner lock's Client sign-in link is up. */
const clientSignInEntry = signal(false);
/** True while a client's sign-out page sits in front of an owner lock it has already written to the host. */
const clientSignOutBehindOwnerLock = signal(false);
/** The client link put an owner session away and no client credential has passed; an owner proof restores it. */
let restoreOwnerSessionAfterClientEntry = false;
/** The owner is proven only when the room gate is really open; the client page gate is never owner proof. */
const ownerProven = () => !ownerLockApplies() || (ownerGate() === "open" && !clientSignInEntry());

/** Owner-gate transitions decide the client-entry page in the same step; no proof or lock can leave it up. */
function setOwnerGate(gate: OwnerGate, clientEntry = false): void {
  batch(() => {
    ownerGate.set(gate);
    clientSignInEntry.set(clientEntry);
  });
}
/** Older data the shell saw before the owner lock hid it; cleared only once owner-proven migration state says none. */
const migrationSeenBehindOwnerLock = signal(false);
/** Started in boot(), not at module load: the migration screen and this module import each other, so a module-load effect can run before that screen's state exists. */
function watchMigrationBehindOwnerLock(): void {
  effect(() => {
    if (migrationPage() !== null) migrationSeenBehindOwnerLock.set(true);
    else if (ownerProven()) migrationSeenBehindOwnerLock.set(false);
  });
}
/** Counted signals packages B and C can subscribe to: the lock page came up / the owner PIN opened the room. */
const ownerUnlockOffered = signal(0);
const ownerUnlockSucceeded = signal(0);
/** Whether the open room has an owner PIN, beside the two counted signals packages B/C subscribe to. */
const pinIsSet = signal(0);
const pinIsSetSeen = signal(false);
/** The biometric unlock the OS currently offers. Package B replaces this one owner; the lock pages never hard-code it. */
const biometricKind = signal<import("../screens/auth/lockInterface").BiometricKind>("none");
const biometricOffer = signal<import("../screens/auth/lockInterface").BiometricKind | null>(null);
const setup = signal<{ pending: string | null; step: string }>({ pending: null, step: "choose" });
const updateStatus = signal<UpdateStatus | null>(null);
const databaseRecoveryCopy = signal<string | null>(null);
/** Why the access state (does the admin have a PIN or an authenticator?) could not be read; set, the app stays locked and the lock screen shows it. */
const accessError = signal<string | null>(null);
let lockedFrom: Session | null = null;
/** Why the account gate cannot open (its read, or the session opening, failed); shown on the gate card. */
const gateError = signal<string | null>(null);
/** The kept values (theme, selection, Recent, ...) are loaded: once, when the account gate first opens. */
let keptLoaded = false;
/** The dev start route's steps for the sign-in and setup screens (screens/auth registers them). */
let accessSteps: ((key: string, value: string) => void) | null = null;
let databasePath = "";
let shellChromeSent: boolean | null = null;
let bootPromise: Promise<void> | null = null;

/** A read-only view of a signal: the accessor without its setters. */
function readOnly<T>(s: Signal<T>): Accessor<T> {
  return () => s();
}

// ---------------------------------------------------------------- persistence (NSH Storage)

/**
 * The Storage key of one of the app's kept values. Selection, Recent and read notifications name taxpayers, so they are
 * kept per database (the key ends in "@<database path>", as the old app's did): a scratch database must not inherit
 * another's. With the path unknown they have no key, and are not kept at all rather than shared between databases.
 */
export function storageKey(key: string, database: string): string | null {
  if (key === KEYS.prefs) return key;
  return database ? `${key}@${database}` : null;
}

async function readLocal<T>(key: string, fallback: T): Promise<T> {
  const stored = storageKey(key, databasePath);
  if (stored === null) return fallback;
  try {
    const raw = await Storage.getItem(stored);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

function writeLocal(key: string, value: unknown): void {
  const stored = storageKey(key, databasePath);
  if (stored === null) return;
  Storage.setItem(stored, JSON.stringify(value)).catch(() => {});
}

// ---------------------------------------------------------------- layout (from the window's width)

/** The narrow (phone) layout: a header, a bottom tab bar, sheets. Every phone and tablet at any width; a desktop window under 600. */
const narrow = computed(() => phoneLayout());
/** The sidebar and the panel float over the page (under 860), and never dock in the narrow layout, which draws neither. */
const overlayMode = computed(() => narrow() || windowSize().width < BREAK.overlays);
const sidebarDocked = computed(() => sidebarOpen() && !overlayMode());
const panelDocked = computed(() => panel() !== null && !overlayMode());
/** The main surface's width: the window less what is docked beside it and the inset. */
const mainWidth = computed(() => {
  // Narrow: the surface is the window's width (no sidebar, no panel, no inset).
  if (narrow()) return Math.max(240, windowSize().width);
  const left = sidebarDocked() ? 248 : 8;
  const right = panelDocked() ? 320 : 8;
  return Math.max(240, windowSize().width - left - right - 2);
});

// ---------------------------------------------------------------- auth (the seam for wave 4)

const authState = () => store.authState();
const isHelpdesk = () => authState().mode === "helpdesk";
const adminHasCode = () => Boolean(authState().has_admin_pin || authState().has_admin_totp);
/** Admin rights: signed in as the admin, or nobody while the admin has no code (the owner is at the keyboard). */
const isAdmin = () => session().kind === "admin" || (session().kind === "open" && !adminHasCode());
// The owner ("Just me") and the help desk admin always start a new tax profile; a taxpayer client
// never does, not even the first one: the create routes themselves refuse a client session.
// Never while the app is locked, so no surface can leak it there.
const canAddTaxpayer = () => !appLocked() && session().kind !== "taxpayer";
/** A taxpayer client session — the access class the owner-only host verbs refuse. */
const isClientSession = () => session().kind === "taxpayer";

/** The owner-lock host state, or null when even it cannot be read. Reading nothing is never "open". */
function readOwnerLockState() {
  try {
    return bir.owner_lock_state();
  } catch (error) {
    accessError.set(errorText(error));
    return null;
  }
}

/** The room gate as the host answers it now. A legacy/test single-room database has no account-room PIN gate. */
function readOwnerGate(): OwnerGate {
  const state = readOwnerLockState();
  if (!state) {
    ownerLockApplies.set(true);
    return "locked";
  }
  ownerLockApplies.set(state.room_open);
  const decision = ownerGateForLockState(state);
  if (decision.gate === "locked" && ownerGate() !== "locked") prefetchBiometricKind();
  if (decision.pinIsSet && !pinIsSetSeen()) pinIsSet.update((n) => n + 1);
  if (state.has_pin !== null) pinIsSetSeen.set(decision.pinIsSet);
  return decision.gate;
}

/** The signed-in account's address, only for the lock page's masked rendering. */
function ownerAccountMasked(): string {
  try {
    return maskAccount(bir.cloud_account_gate().email ?? "");
  } catch {
    return "•••";
  }
}

/** A first-run step is incomplete even while the owner lock hides it. */
function setupStepPending(): boolean {
  return (FIRST_RUN_GATE() && !authState().setup_complete) || setup().pending !== null || setup().step !== "choose";
}

/** Older data is pending while visible, and still pending after a lock hid a page this shell saw. */
function olderDataPendingForClientGate(): boolean {
  return migrationPage() !== null || migrationSeenBehindOwnerLock();
}

/** The page-facing lock state: host facts plus presentation facts the host does not know. */
function prefetchBiometricKind(): void {
  biometricKind.set("none");
  void bir.owner_biometric_state()
    .then((state) => biometricKind.set(state.enabled ? state.kind : "none"))
    .catch(() => biometricKind.set("none"));
}

function ownerLockPageState() {
  const state = readOwnerLockState() ?? {
    room_open: true,
    store_lost: true,
    has_pin: true,
    has_credential: true,
    needs_totp: false,
    totp_proven: false,
    first_pin_proof_required: false,
    first_pin_proof_proven: false,
    recovery_key: false,
    device_proof: false,
    reset_proven: false,
    set_at: null,
    unlocked: false,
    failures: 0,
    wait_secs: 0,
  };
  let waiting = 0;
  try {
    waiting = bir.returns_waiting_count();
  } catch {
    waiting = 0;
  }
  let clientSignIn = false;
  try {
    clientSignIn = bir.client_handoff_state().enabled;
  } catch {
    clientSignIn = false;
  }
  const preAppPagePending = olderDataPendingForClientGate() || setupStepPending();
  return { ...state, account_masked: ownerAccountMasked(), biometric: biometricKind(), returns_waiting: waiting, client_sign_in: clientSignIn && !preAppPagePending };
}

/** The account room is open now: reload/enter the app through the ordinary account-open path. */
async function ownerPinAccepted(): Promise<void> {
  const restoreClientEntry = restoreOwnerSessionAfterClientEntry;
  restoreOwnerSessionAfterClientEntry = false;
  // A deferred first claim may have replaced what the room holds inside the owner proof. Drop the
  // first-run/auth read before the owner-gate signal can redraw it, then read migration the same way.
  store.forget("auth_state");
  // The host hides an offer while the owner lock is up. Read it again after every owner proof and
  // before the frame can open: an offer page or the legacy unlock page then stands in front of Home.
  rereadMigration();
  ownerUnlockSucceeded.update((n) => n + 1);
  await accountOpened(bootStart);
  // Client entry put the owner's session away without any client credential passing. Every verified
  // owner proof restores it here, once the room gate is really open; a verified client never takes this path.
  // A client sign-out leaves the taxpayer frame it dropped in lockedFrom: the owner proof ends on
  // the owner's Home, never back on the client page and never in the client's frame.
  if ((restoreClientEntry || appLocked()) && ownerGate() === "open") {
    // A client sign-out leaves the legacy sign-in lock up; owner proof ends on owner Home, never a client frame.
    const restore = restoreClientEntry && lockedFrom?.kind !== "taxpayer" ? (lockedFrom ?? { kind: "open" as const }) : { kind: "open" as const };
    startSession(restore);
  }
}


/** Drop a client frame after the host ends its record while the owner room stays locked; this is not an owner session start. */
function dropTaxpayerSessionForLockedOwner(): void {
  if (session().kind !== "taxpayer") return;
  batch(() => {
    session.set({ kind: "open" });
  });
  lockedFrom = null;
  sessionChanged();
  store.bump();
  applyScope();
}

/** The platforms whose OS owner proof can use a fresh email sign-in's one locked reset. */
function ownerProofCanReset(): boolean {
  return platform.os === "macos" || platform.os === "windows" || platform.os === "ios";
}

/** The real adapter behind the owner lock and Set PIN components. Packages B/C build on these host verbs and signals. */
const ownerLockFace: LockInterface = {
  lockState: ownerLockPageState,
  biometricKind: readOnly(biometricKind),
  verify: async (pin) => {
    try {
      const before = readOwnerLockState();
      // A failed first read proves nothing either way: it must never turn into "Wrong PIN".
      const clientBefore = session().kind === "taxpayer" || before === null || (before?.has_pin as boolean | null) === null;
      const matched = await bir.verify_owner_pin(pin);
      if (matched) setOwnerGate(readOwnerGate());
      // A verified owner proof in a client session has already ended that session in the host;
      // mirror that here before opening the owner's room, or the frame keeps the client's scope.
      if (matched && session().kind === "taxpayer") startSession({ kind: "open" });
      if (matched) await ownerPinAccepted();
      if (matched) return { kind: "ok" as const };
      // owner_lock_state is redacted in a client session. A correct first proof clears that client record
      // in the host but still answers false, so the credential facts becoming readable is the host's own
      // sign that this was the client-ending proof rather than a wrong PIN.
      if (clientBefore) {
        const after = readOwnerLockState();
        if (after?.has_pin === true) return { kind: "client-ended" as const };
        // A read failure anywhere in the check is never a wrong PIN: say to try again.
        if (before === null || after === null) return { kind: "retry" as const };
      }
      return { kind: "wrong" as const };
    } catch (error) {
      const state = readOwnerLockState();
      if (!state || state.store_lost) return { kind: "lost" as const };
      if (state.wait_secs > 0) return { kind: "wait" as const, secs: state.wait_secs };
      throw error;
    }
  },
  verifyTotp: async (token) => {
    try {
      const matched = bir.verify_owner_totp(token);
      if (matched) setOwnerGate(readOwnerGate());
      return matched ? { kind: "ok" as const } : { kind: "wrong" as const };
    } catch (error) {
      const state = readOwnerLockState();
      if (!state || state.store_lost) return { kind: "lost" as const };
      if (state.wait_secs > 0) return { kind: "wait" as const, secs: state.wait_secs };
      throw error;
    }
  },
  set: async (pin) => {
    try {
      await bir.set_owner_pin(pin);
    } catch (error) {
      const message = errorText(error);
      if (message.includes("Prove this older data is yours first")) setOwnerGate(readOwnerGate());
      else if (message.includes("Unlock with your current PIN first")) setOwnerGate("locked");
      throw error;
    }
    pinIsSet.update((n) => n + 1);
    const lockState = readOwnerLockState();
    if (lockState && !lockState.unlocked) {
      // A reset after the owner proof (Forgot PIN, or the authenticator before it) reaches here with the
      // room still locked, and set_owner_pin writes the PIN without opening it. The person just proved
      // ownership and chose this PIN, so it opens the room directly instead of being asked for once more
      // on the lock page. A refused verify (the wrong-try wait) simply leaves the lock page as before.
      await bir.verify_owner_pin(pin);
    }
    const offer = await bir.owner_biometric_state().catch(() => ({ kind: "none" as const, enabled: false }));
    if (offer.kind !== "none" && !offer.enabled) {
      biometricOffer.set(offer.kind);
      setOwnerGate("offer");
    } else {
      await ownerPinAccepted();
    }
  },
  biometric: biometricUnlockAction({
    unlockOffered: () => ownerUnlockOffered.update((n) => n + 1),
    unlockSucceeded: () => {
      void ownerPinAccepted();
    },
    clientEnded: () => {
      // The host ended the client record but deliberately kept the owner room locked. Drop the
      // frame's stale taxpayer session without opening the room; the owner proof is asked next.
      dropTaxpayerSessionForLockedOwner();
      toast("Client sign-in ended. Enter the owner PIN or recovery key to open Buwiz Forms.", "lock");
    },
  }),
  forgot: async () => {
    // Linux has no OS owner check. Where the OS can check the owner, the proof may use a fresh
    // email sign-in's one locked reset; every unavailable or unverified answer keeps the plain fallback.
    if (!ownerProofCanReset()) return false;
    try {
      const answer = await proveOwnerForForgotPin();
      if (answer.proof === "verified") {
        dropTaxpayerSessionForLockedOwner();
        const state = readOwnerLockState();
        if (state?.first_pin_proof_required === true) setOwnerGate(readOwnerGate());
        else if (state?.reset_proven === true) setOwnerGate("set");
        else return false;
        return true;
      }
    } catch {
      // A host error is not an owner proof; the page keeps its plain fallback.
    }
    return false;
  },
  deviceProofAvailable: () => ownerProofCanReset() && readOwnerLockState()?.device_proof === true,
  useRecoveryKey: (key) => {
    try {
      const ok = bir.use_recovery_key(key);
      if (ok) setOwnerGate(readOwnerGate());
      return ok;
    } catch {
      return false;
    }
  },
  startReset: async () => {
    try {
      const answer = await bir.cloud_pin_reset_start(null);
      return answer.step === "code"
        ? { kind: "code" as const, expires_in: answer.expires_in }
        : { kind: "unavailable" as const, message: answer.message };
    } catch {
      return { kind: "unavailable" as const, message: null };
    }
  },
  verifyReset: async (code) => {
    try {
      const answer = await bir.cloud_pin_reset_verify(code);
      if (answer.outcome === "verified") {
        dropTaxpayerSessionForLockedOwner();
        if (readOwnerLockState()?.first_pin_proof_required === true) setOwnerGate(readOwnerGate());
        else setOwnerGate("set");
        return { kind: "verified" as const };
      }
      return { kind: answer.outcome, message: answer.message };
    } catch {
      return { kind: "unavailable" as const, message: null };
    }
  },
  signOut: async () => {
    bir.cloud_pin_reset_cancel();
    await flushLeaveHooks();
    await bir.cloud_account_sign_out();
    lockCloud();
  },
  clientSignIn: () => {
    if (olderDataPendingForClientGate() || setupStepPending()) return;
    endSession(undefined, true, true);
    // Only the page gate opens: the host room stays locked until the client's own verified PIN
    // signs in through sign_in_taxpayer_pin/totp, which writes exactly that client's scope.
    restoreOwnerSessionAfterClientEntry = true;
    setOwnerGate("open", true);
  },
};

/** Leave the client sign-in page without opening anything: locking still asks the owner's PIN. */
function backToOwnerPin(): void {
  if (!ownerPinLockAvailable()) return;
  lockOwnerNow();
}

/** Whether the sign-in page can offer the way back to the owner's PIN lock. */
function ownerPinLockAvailable(): boolean {
  return clientSignInEntry() || (ownerLockApplies() && pinIsSetSeen());
}

/** Lock the account room now. False only where this database is not an account room or it has no credential to lock behind. */
function lockOwnerNow(): boolean {
  clientSignOutBehindOwnerLock.set(false);
  // Signed out there is no account room open and no owner state to hide. The host lock is deliberately a
  // no-op there too; never reset the email page the person was typing into.
  if (cloudLocked()) return false;
  // A typed amount can still be inside the form's debounce: save it before the host closes the room.
  formUi.leaveFocused();
  let locked = false;
  try {
    locked = bir.lock_now();
  } catch {
    locked = true;
  }
  if (!locked) return false;
  prefetchBiometricKind();
  return lockWithSessionReset(() => {
    if (!locked) return false;
    store.cancelRereads();
    dismissToast();
    batch(() => {
      panel.set(null);
      overlay.set(null);
      // The host decides what the lock leaves in front: a room with only client credentials
      // still has no owner PIN to type, so its owner proof page is "set", not "locked".
      setOwnerGate(readOwnerGate());
      ownerUnlockOffered.update((n) => n + 1);
    });
    // The host now hides older data behind this lock; drop the cached migration page in the same
    // reset, or its dead page stays in front of the owner gate until restart.
    rereadMigration();
    return true;
  }, sessionChanged);
}

/** Toolbar, sidebar, taxpayer picker and filing menus: false on the account gate, first launch and the sign-in screen. */
const chromeVisible = computed(
  () =>
    booted() &&
    migrationPage() === null &&
    ownerProven() &&
    shellChromeVisible({
      booted: true,
      cloudLocked: cloudLocked(),
      appLocked: appLocked(),
      mode: authState().setup_complete ? (authState().mode ?? "solo") : FIRST_RUN_GATE() ? null : "solo",
      setupPending: setup().pending,
      setupStep: setup().step,
    }),
);

/** First launch has not picked "Just me" or "I help other taxpayers" yet (only where first-run setup is on). */
const needsSetup = () => FIRST_RUN_GATE() && !authState().setup_complete && ownerProven();

function applyScope(): void {
  const s = session();
  store.setScope(s.kind === "taxpayer" ? s.root : null);
}

/**
 * Whether the admin has a PIN or an authenticator, asked of the host now. Never the cached read (store.authState): its fallback while
 * the host cannot answer is "no code", and a lock must not open on a fallback. `true`/`false` is the host's own answer; `null` means
 * the host could not say (its sentence is in accessError, and the app is to stay locked).
 */
function readAccess(): boolean | null {
  try {
    const state = bir.auth_state();
    store.forgetWhere(/^auth_state$/);
    accessError.set(null);
    return Boolean(state.has_admin_pin || state.has_admin_totp);
  } catch (error) {
    accessError.set(errorText(error));
    return null;
  }
}

/** The lock screen's Retry after the access state could not be read: asks again; the sign-in (or the frame) comes only on an answer. */
function retryAccess(): void {
  if (accessError() === null) return;
  const code = readAccess();
  // One line per press, on the console (the daily log needs the database this card may be locked out of).
  console.warn(`Try again on the locked card: ${code === null ? `still locked: ${accessError()}` : "opened"}`);
  if (code !== null) appLocked.set(code);
}

/** The agent host must refuse while the app is locked: the Buwiz gate, the sign-in lock, or not booted yet (first-run setup is not a lock). */
const agentLocked = () => agentLockActive({ booted: booted(), cloudLocked: cloudLocked(), appLocked: appLocked(), ownerGate: ownerGate() });

let agentAccessSent: string | null = null;

/** Tells the agent host who may use the app (src/agent.rs). Call it from an effect: it reads the signals it depends on. No-op when unchanged. */
function syncAgentAccess(): void {
  const locked = agentLocked();
  const taxpayerSession = session().kind === "taxpayer";
  const sent = `${locked}|${taxpayerSession}`;
  if (agentAccessSent === sent) return;
  agentAccessSent = sent;
  try {
    setAgentAccess(locked, taxpayerSession);
  } catch {
    agentAccessSent = null;
  }
}

/** Why the last taxpayer sign-in was refused, or null (the sign-in card shows it). */
const clientSessionRefusal = signal<string | null>(null);
let clientClearRetry: ReturnType<typeof setTimeout> | null = null;


// ---------------------------------------------------------------- selection

const taxpayer = computed<Taxpayer | null>(() => {
  const list = store.taxpayers();
  return list.find((t) => t.tin_root === selRoot()) ?? firstOwnerTaxpayer(list);
});
const branch = computed<Branch | null>(() => {
  const t = taxpayer();
  if (!t) return null;
  return t.branches.find((b) => b.code === selCode()) ?? t.branches[0] ?? null;
});
const isFresh = () => taxpayer() === null;
/** Whether the taxpayers could not be read: having none to show is then no sign of a new account. */
const taxpayersUnread = () => {
  store.taxpayers();
  return store.failed("taxpayers");
};
const years = computed(() => {
  const b = branch();
  if (!b) return [];
  const listed = store.taxYears(b.tin);
  const r = route();
  const requested = r.view === "profile" && r.params.fromForm === true ? r.params.year : undefined;
  if (typeof requested !== "number" || !Number.isInteger(requested) || listed.includes(requested)) return listed;
  const bounds = store.yearBounds();
  if (requested < bounds.min || requested > bounds.max) return listed;
  // A return can exist before its year is added to the profile's forms list.
  return [...listed, requested].sort((a, b) => a - b);
});
/** The selected year, kept valid: this year if the branch has it, else its latest. */
const year = computed<number | null>(() => {
  const ys = years();
  const picked = selYear();
  if (picked !== null && ys.includes(picked)) return picked;
  const now = new Date().getFullYear();
  return ys.includes(now) ? now : ys.length ? ys[ys.length - 1] : null;
});
const yearForms = computed(() => {
  const b = branch();
  const y = year();
  return b && y ? store.yearlyForms(b.tin, y) : [];
});
const templates = computed(() => {
  const b = branch();
  return b ? store.templates(b.tin) : [];
});

/** The branch a full TIN names in this database, if any. */
function branchFor(tin: string): Branch | null {
  const t = store.taxpayers().find((x) => x.tin_root === String(tin).slice(0, 9));
  return t ? (t.branches.find((b) => b.tin === String(tin)) ?? null) : null;
}

function selectTaxpayer(root: string, opts: { quiet?: boolean; code?: string } = {}): void {
  const t = store.taxpayers().find((x) => x.tin_root === root);
  if (!t) return;
  batch(() => {
    selRoot.set(root);
    selCode.set(opts.code && t.branches.some((b) => b.code === opts.code) ? opts.code : (t.branches[0]?.code ?? null));
    selYear.set(null);
  });
  saveSelection();
  if (!opts.quiet) toast(`Switched to ${t.name}`);
}

function selectBranch(code: string): void {
  batch(() => {
    selCode.set(code);
    selYear.set(null);
  });
  saveSelection();
}

/** Keeps the taxpayer and branch the frame is on (the effective ones: nothing chosen yet means the first taxpayer). */
function saveSelection(): void {
  writeLocal(KEYS.selection, { root: taxpayer()?.tin_root ?? null, code: branch()?.code ?? null });
}

function selectYear(y: number): void {
  selYear.set(y);
}

/** What the frame is on now (the effective taxpayer and branch, as saveSelection keeps them). */
function currentSelection(): Selection {
  return { root: taxpayer()?.tin_root ?? null, code: branch()?.code ?? null, year: selYear() };
}

/**
 * Puts the frame back on the taxpayer and branch a stop was left on (Back and Forward), and the year with them. Nothing changes
 * when the frame is there already, or when that taxpayer is gone from the database.
 */
function restoreSelection(sel: Selection): void {
  if (!sel.root) return;
  if (taxpayer()?.tin_root === sel.root && branch()?.code === sel.code) return;
  if (!store.taxpayers().some((t) => t.tin_root === sel.root)) return;
  selectTaxpayer(sel.root, { quiet: true, code: sel.code ?? undefined });
  selYear.set(sel.year);
}

// ---------------------------------------------------------------- toasts

function iconOf(name: string | undefined): IconName | undefined {
  return name && name in ICONS ? (name as IconName) : undefined;
}

/**
 * A toast at the bottom (the Toaster mounted by the frame); answers its id (dismissToast closes it). `icon`: an icon name of
 * ui/icons; others show the default. `action`: a button on the toast (the form page's Undo), shown with the countdown bar.
 */
export function toast(message: string, icon?: string, action?: { label: string; onPress: () => void }): string {
  return kitToast(message, { icon: iconOf(icon), action });
}

// ---------------------------------------------------------------- navigation

/** Mail is there only while the account's server has it switched on, and never in a session of one taxpayer (the mail is the account's). */
const mailOn = (): boolean => store.mailState().on;

/** A view that cannot show now, so that Home does: one that needs a taxpayer while none exists, Mail while it is switched off. */
const standsBack = (v: ViewName): boolean => (ROUTES[v].needsTaxpayer && isFresh()) || (v === "mail" && !mailOn());

/** The view the frame shows: Home in the place of one that stands back. */
const view = computed<ViewName>(() => {
  const v = route().view;
  return standsBack(v) ? "home" : v;
});

function sameParams(a: ViewParams, b: ViewParams): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Moving anywhere closes the layers that float over the page (the sidebar and panel below 860 points). */
function closeTransient(): void {
  if (overlayMode()) {
    batch(() => {
      sidebarOpen.set(false);
      panel.set(null);
    });
  }
}

// ---- leaving a screen

/** What a before-leave hook may report. */
export interface LeaveHookResult {
  /** Exact warnings the work already showed, which a session-ending caller may show again after the session state is put away. */
  keepToasts?: string[];
}

/** What a screen registers with beforeLeave: it runs before the app leaves the screen, and may take a while. */
export type LeaveHook = () => void | LeaveHookResult | Promise<void | LeaveHookResult>;
/** The longest the app waits for the beforeLeave hooks (all of them together); then it leaves anyway. */
export const LEAVE_HOOKS_CAP_MS = 3000;

const leaveHooks = new Set<LeaveHook>();
/** The moves that wait for the hooks, in order; null when none does. */
let leaving: Promise<void> | null = null;

/**
 * A screen with work to finish before the app leaves it (the form page's pending edits) registers it here, and unregisters
 * with the function this returns when it goes. go(), replace(), back(), forward() and quit() wait for every registered
 * hook, 3 seconds at most, before they move; a hook that throws is logged and does not stop the move. With no hook
 * registered a move happens at once, as it always did.
 */
function beforeLeave(hook: LeaveHook): () => void {
  const entry: LeaveHook = () => hook(); // two registrations of one function stay two
  leaveHooks.add(entry);
  return () => {
    leaveHooks.delete(entry);
  };
}

// ---- the session changes

/** What a screen registers with onSessionChange: it puts the screen's own state back to how a first visit finds it. */
export type SessionChangeHook = () => void;

const sessionHooks = new Set<SessionChangeHook>();

/**
 * A screen that keeps state in module-level signals (its filters, a pick, a search, an open edit with typed values) registers
 * the reset of that state here, so it does not outlive the session it belongs to: the next person in help-desk mode starts
 * from the defaults and sees nothing of the last one's selection. The hooks run, synchronously and in registration order,
 * when the app locks, signs out, unlocks (a sign-in, the account gate opening again) and when another taxpayer signs in; a
 * hook that throws is logged and does not stop the others. Returns the function that unregisters it.
 */
function onSessionChange(hook: SessionChangeHook): () => void {
  const entry: SessionChangeHook = () => hook(); // two registrations of one function stay two
  sessionHooks.add(entry);
  return () => {
    sessionHooks.delete(entry);
  };
}

function sessionChanged(): void {
  for (const hook of [...sessionHooks]) {
    try {
      hook();
    } catch (error) {
      store.logScreen("warn", `resetting a screen for the next session: ${errorText(error)}`);
    }
  }
}

// The frame's own state of the same kind: the palette's search and the New return dialog's picks.
onSessionChange(() => {
  batch(() => {
    paletteQuery.set("");
    paletteIndex.set(0);
    newReturn.set(NEW_RETURN);
  });
});

/** Runs every registered hook and waits for them all, but not longer than LEAVE_HOOKS_CAP_MS; answers the warnings they ask a session-ending caller to keep. */
async function runLeaveHooks(): Promise<string[]> {
  if (!leaveHooks.size) return [];
  let timer: ReturnType<typeof setTimeout> | undefined;
  let capped = false;
  const cap = new Promise<"capped">((done) => {
    timer = setTimeout(() => {
      capped = true;
      done("capped");
    }, LEAVE_HOOKS_CAP_MS);
  });
  const keepToasts: string[] = [];
  const finished = Promise.all(
    [...leaveHooks].map(async (hook) => {
      try {
        keepToasts.push(...((await hook())?.keepToasts ?? []));
      } catch (error) {
        store.logScreen("warn", `before leaving a screen: ${errorText(error)}`);
      }
    }),
  ).then(() => "finished" as const);
  await Promise.race([finished, cap]);
  clearTimeout(timer);
  if (capped) store.logScreen("warn", `A screen did not finish its work in ${LEAVE_HOOKS_CAP_MS / 1000} seconds; the app moved on.`);
  return keepToasts;
}

/** Runs the screens' before-leave work without navigating away: session-ending actions such as Sign Out need it before they revoke access. Answers the exact warnings to show again after access is gone. */
async function flushLeaveHooks(): Promise<string[]> {
  return runLeaveHooks();
}

/** Bumped each time the account gate closes: a move queued before the gate belongs to the session that is gone. */
let sessionGeneration = 0;

/** Does `move` now when no screen has a hook to wait for, else once the hooks are done (after any move that waits already). */
function leave(move: () => void): void {
  const generation = sessionGeneration;
  const moveIfCurrent = () => {
    if (sessionGeneration === generation) move();
  };
  if (!leaveHooks.size && leaving === null) return moveIfCurrent();
  const step: Promise<void> = (leaving ?? Promise.resolve())
    .then(runLeaveHooks)
    .then(() => moveIfCurrent())
    .catch((error) => store.logScreen("error", `moving: ${errorText(error)}`))
    .then(() => {
      if (leaving === step) leaving = null;
    });
  leaving = step;
}

/** Resolves when every move that waited for the hooks has happened (at once when none waits). */
function settled(): Promise<void> {
  return leaving ?? Promise.resolve();
}

/** The steps that end the run, as one object so a test can stand in for them; the app never changes it. */
export const quitSteps = {
  /**
   * Whether this platform ends the run when asked: the desktops. Elsewhere NSH's `Application.quit()` and `restart()` do nothing
   * (a phone, where only the agent's quit gets here), and an app whose door was shut would go on running with every call refused.
   */
  ends: (): boolean => isAvailable && platform.desktop,
  /** The door's quit path: the submission worker stops and the database is checkpointed (safe to call twice). */
  shutdown: (): void => shutdown(),
  /** The application ends. */
  end: (): void => Application.quit(),
};

/**
 * What ends the run once every screen has finished its work: the door's quit path first, then `then` (the app ends). A caller that
 * ends the run its own way (the updater's install and restart) calls this inside its exit, so no way out skips the door's shutdown.
 * Where the platform does not end the run (`quitSteps.ends`), neither happens: the app stays open and its door keeps answering.
 */
function endRun(then: () => void = () => quitSteps.end()): void {
  if (!quitSteps.ends()) {
    store.logScreen("warn", "quit: this platform does not end the run; the app stays open");
    return;
  }
  try {
    quitSteps.shutdown();
  } catch (error) {
    store.logScreen("warn", `quit: ${errorText(error)}`);
  }
  then();
}

/**
 * Quits the app (desktops) once the screens' beforeLeave hooks are done, 3 seconds at most, then the door shuts down and the app ends:
 * every caller gets all three. `exit` replaces what happens after the hooks (a test's stand-in; the updater, which calls endRun inside it).
 */
async function quit(exit: () => void = endRun): Promise<void> {
  await runLeaveHooks();
  exit();
}

// ---- moves

/**
 * Opens a view. Views that need a taxpayer fall back to Home when none exists; dev views only open in the dev
 * environment. Moving to another view (or to the same view with other params) pushes the history and clears Forward.
 * The history keeps the taxpayer the frame was on, so Back and Forward put it back.
 */
export function go(name: ViewName | "cron_tasks", params: ViewParams = {}): void {
  navigate(name, params, currentSelection());
}

/** go() for a caller that changed the selection as part of the move: `from` is what the screen being left was on. */
function navigate(name: ViewName | "cron_tasks", params: ViewParams, from: Selection): void {
  // Behind the account gate there is no frame to move: a click that reaches here anyway goes nowhere.
  if (cloudLocked()) return;
  leave(() => {
    let target: ViewName;
    if (name === "cron_tasks") {
      // Background tasks live in Settings > Jobs.
      target = "settings";
      params = { ...params, section: "jobs" };
    } else {
      target = name;
    }
    const meta = ROUTES[target];
    if (standsBack(target) || (meta.dev && !devRouteAllowed(target))) {
      target = "home";
      params = {};
    }
    const here = route();
    if (target !== here.view || !sameParams(here.params, params)) {
      batch(() => {
        history.set([...history().slice(-49), { route: here, sel: from }]);
        forward.set([]);
        route.set({ view: target, params, seq: ++seq });
      });
    }
    closeTransient();
  });
}

/** Shows another view in place of the current one: no history entry (a switch between two views of one page, a redirect). */
export function replace(name: ViewName, params: ViewParams = {}): void {
  // Behind the account gate there is no frame to retarget: a resolution that arrives here anyway goes nowhere.
  if (cloudLocked()) return;
  leave(() => {
    const meta = ROUTES[name];
    if (standsBack(name) || (meta.dev && !devRouteAllowed(name))) return;
    route.set({ view: name, params, seq: ++seq });
    closeTransient();
  });
}

/** Back one step, onto the taxpayer that screen was left on. False when there is none. */
export function back(): boolean {
  if (lastAlive(history()) < 0) return false;
  leave(() => {
    const h = history();
    // Stops whose taxpayer is gone are dropped on the way.
    const at = lastAlive(h);
    if (at < 0) return;
    const stop = h[at];
    const here: Stop = { route: route(), sel: currentSelection() };
    restoreSelection(stop.sel);
    batch(() => {
      forward.set([...forward(), here]);
      history.set(h.slice(0, at));
      route.set({ ...stop.route, seq: ++seq });
    });
    closeTransient();
  });
  return true;
}

/** Forward one step, onto the taxpayer that screen was left on. False when there is none. */
export function forwardOne(): boolean {
  if (lastAlive(forward()) < 0) return false;
  leave(() => {
    const f = forward();
    const at = lastAlive(f);
    if (at < 0) return;
    const stop = f[at];
    const here: Stop = { route: route(), sel: currentSelection() };
    restoreSelection(stop.sel);
    batch(() => {
      history.set([...history(), here]);
      forward.set(f.slice(0, at));
      route.set({ ...stop.route, seq: ++seq });
    });
    closeTransient();
  });
  return true;
}

/** The key a FormTarget holds for a stored return's key: a number, or null when there is none (text that is no number is none). */
function targetKey(key: number | string | null | undefined): number | null {
  return key == null || Number.isNaN(Number(key)) ? null : Number(key);
}

/** A stored return, by what names it. */
interface SavedReturn {
  tin: string;
  formCode: string;
  year: number;
  period: number;
  key: number | null;
}

/** An amendment that is stored now is a return: every place that would still start it again (the page on screen, Back, Forward) opens the saved return. */
function settleAmendment(saved: SavedReturn): void {
  retargetStops((t) => (t.mode === "amend" && names(t, saved) ? { ...t, mode: "return", key: saved.key } : t));
}

/** Whether a form's target names this stored return. */
function names(t: FormTarget, saved: SavedReturn): boolean {
  return t.tin === saved.tin && t.formCode === saved.formCode && t.year === saved.year && t.period === saved.period && targetKey(t.key) === saved.key;
}

/** Moves the form pages the screen, Back and Forward hold by `map` (the same target when nothing changes). */
function retargetStops(map: (t: FormTarget) => FormTarget): void {
  const settle = (r: Route): Route => {
    const t = r.view === "form" ? (r.params.target as FormTarget | undefined) : undefined;
    const next = t && map(t);
    return !t || next === t ? r : { ...r, params: { ...r.params, target: next } };
  };
  const settleStops = (stops: Stop[]): Stop[] => {
    const next = stops.map((s) => {
      const r = settle(s.route);
      return r === s.route ? s : { ...s, route: r };
    });
    return next.some((s, i) => s !== stops[i]) ? next : stops;
  };
  batch(() => {
    const here = settle(route());
    if (here !== route()) route.set(here);
    const h = settleStops(history());
    if (h !== history()) history.set(h);
    const f = settleStops(forward());
    if (f !== forward()) forward.set(f);
  });
}

/**
 * The form page shows another return than the one it opened (a sample became its return, an offer loaded one): the route
 * follows, the page stays. A return that is stored now is no new amendment any more, wherever the history names it. moved:
 * the target this same return had before its new date.
 */
function retarget(target: FormTarget, moved?: FormTarget): void {
  if (moved) return followMoved(target, moved);
  const cur = route();
  // No gate refusal needed here: the reset to Home has removed the form route, so a late retarget writes nothing.
  if (cur.view === "form") route.set({ ...cur, params: { target } });
  if (target.mode === "return") {
    settleAmendment({ tin: target.tin, formCode: target.formCode, year: target.year, period: target.period, key: targetKey(target.key) });
  }
}

/** A return its new date moved: only the places that name it follow (its last save may land while another form is on screen). */
function followMoved(target: FormTarget, moved: FormTarget): void {
  const old: SavedReturn = { tin: moved.tin, formCode: moved.formCode, year: moved.year, period: moved.period, key: targetKey(moved.key) };
  retargetStops((t) => (t.mode === "return" && names(t, old) ? target : t));
  const named = (t: FormTarget) => ({ tin: t.tin, code: t.formCode, year: t.year, period: t.period, returnKey: t.key });
  const next = moveRecent(recent(), named(moved), named(target));
  if (next === recent()) return;
  recent.set(next);
  writeLocal(KEYS.recent, next);
}

export function openProfile(editSection?: string): void {
  go("profile", editSection ? { edit: editSection } : {});
}

/** Search picked a taxpayer: it opens on its Tax profile, wherever search was opened from. */
export function openTaxpayer(root: string): void {
  const from = currentSelection();
  if (taxpayer()?.tin_root !== root) selectTaxpayer(root);
  navigate("profile", {}, from);
}

/** Search picked a branch: select it and open the Tax profile, as for a taxpayer. */
export function openBranch(root: string, code: string): void {
  const from = currentSelection();
  if (taxpayer()?.tin_root === root) selectBranch(code);
  else selectTaxpayer(root, { code });
  navigate("profile", {}, from);
}

// ---------------------------------------------------------------- recent returns

function pushRecent(opts: RecentInput): void {
  const next = addRecent(recent(), opts);
  if (next === recent()) return;
  recent.set(next);
  writeLocal(KEYS.recent, next);
}

/** A return was changed and saved: it moves to the top of Recent, and an amendment's first save makes it a stored return in the history. */
function bumpRecentReturn(opts: RecentInput): void {
  settleAmendment({ tin: String(opts.tin), formCode: opts.code, year: opts.year, period: opts.period, key: targetKey(opts.returnKey) });
  const next = bumpRecent(recent(), opts);
  recent.set(next);
  writeLocal(KEYS.recent, next);
}

/** A route that names a return (the form page) with its TIN moved by `map`; the same route when it names none or the TIN stays. */
function remapRoute(r: Route, map: (tin: string) => string): Route {
  const t = r.view === "form" ? (r.params.target as FormTarget | undefined) : undefined;
  if (!t) return r;
  const tin = map(String(t.tin));
  return tin === String(t.tin) ? r : { ...r, params: { ...r.params, target: { ...t, tin } } };
}

/** A selection (taxpayer root and branch code) moved by `map`, which takes and gives the 14-digit TIN. */
function remapSelection(sel: Selection, map: (tin: string) => string): Selection {
  if (!sel.root) return sel;
  const was = sel.root + (sel.code ?? "00000");
  const now = map(was);
  return now === was ? sel : { ...sel, root: now.slice(0, 9), code: sel.code === null ? null : now.slice(9) };
}

function remapStops(stops: Stop[], map: (tin: string) => string): Stop[] {
  const next = stops.map((s) => {
    const r = remapRoute(s.route, map);
    const sel = remapSelection(s.sel, map);
    return r === s.route && sel === s.sel ? s : { route: r, sel };
  });
  return next.some((s, i) => s !== stops[i]) ? next : stops;
}

/**
 * Rewrite what names a TIN after a TIN or branch-code move, so it still opens: Recent, every stop of the history and of Forward (the
 * route's return and the selection it was left on), and the page on screen. `map` takes and gives the 14-digit TIN.
 */
function remapRecent(map: (tin: string) => string): void {
  const next = recent().map((r) => recentEntry({ ...r, tin: map(String(r.tin)) }));
  recent.set(next);
  writeLocal(KEYS.recent, next);
  batch(() => {
    const h = remapStops(history(), map);
    if (h !== history()) history.set(h);
    const f = remapStops(forward(), map);
    if (f !== forward()) forward.set(f);
    const here = remapRoute(route(), map);
    if (here !== route()) route.set(here);
  });
}

/**
 * Whether a stop can still be shown: its taxpayer (the selection it was left on, the return its page names) is in the database.
 * A taxpayer that was deleted leaves stops that would show the profile, or a form, of whoever is first now. With no taxpayer at all
 * (or none the host would list) nothing can be told: the stop stays, and the view falls to Home by itself.
 */
function stopAlive(stop: Stop): boolean {
  const roots = new Set(store.taxpayers().map((t) => t.tin_root));
  if (!roots.size) return true;
  const target = stop.route.view === "form" ? (stop.route.params.target as FormTarget | undefined) : undefined;
  if (stop.sel.root && !roots.has(stop.sel.root)) return false;
  if (target && !roots.has(String(target.tin).slice(0, 9))) return false;
  return true;
}

/** The index of the stop nearest the end that can still be shown, or -1. */
function lastAlive(stops: Stop[]): number {
  for (let i = stops.length - 1; i >= 0; i--) if (stopAlive(stops[i])) return i;
  return -1;
}

/** Opens a return on the form page: selects its taxpayer and branch (the context pill names whose return it is). */
export function openReturn(opts: OpenReturnOptions): void {
  if (isFresh()) {
    toast(FRESH_HINT);
    return;
  }
  const owner = branchFor(opts.tin);
  if (!owner) {
    toast("That return belongs to a taxpayer that is not in this database.", "triangle-alert");
    return;
  }
  // Back goes to the taxpayer the screen being left was on, not the one this return belongs to.
  const from = currentSelection();
  if (branch()?.tin !== owner.tin) selectTaxpayer(String(opts.tin).slice(0, 9), { quiet: true, code: owner.code });
  overlay.set(null);
  const mode = opts.mode ?? "return";
  // A library sample is no return, and a filed original is a snapshot: neither is a recent return.
  if (mode === "return" || mode === "amend") {
    pushRecent({ tin: opts.tin, code: opts.code, year: opts.year, period: opts.period, returnKey: opts.returnKey ?? null });
  }
  const target: FormTarget = {
    tin: opts.tin,
    formCode: opts.code,
    year: opts.year,
    period: opts.period,
    key: targetKey(opts.returnKey),
    mode,
    snapshotId: opts.snapshotId,
    newKey: opts.newKey,
    newKeyFrom: opts.newKeyFrom,
    start: opts.start,
    openParts: opts.openParts,
  };
  navigate("form", { target }, from);
}

// ---------------------------------------------------------------- layers

function toggleSidebar(): void {
  if (!chromeVisible() || narrow()) return;
  batch(() => {
    const open = !sidebarOpen();
    sidebarOpen.set(open);
    if (open && overlayMode()) panel.set(null);
  });
}

/** A panel closes from its own trigger (the pill or the bell) and Esc. */
function togglePanel(which: PanelName): void {
  if (!chromeVisible()) return;
  batch(() => {
    const next = panel() === which ? null : which;
    panel.set(next);
    if (next) {
      lastPanel.set(next);
      if (overlayMode()) sidebarOpen.set(false);
    }
  });
}

/** The title-bar panel button: hide the panel, or reopen the last one. */
function toggleRightPanel(): void {
  togglePanel(panel() ?? lastPanel());
}

function closePanel(): void {
  panel.set(null);
}

/**
 * The window crossed 860 points (or just opened): below it the sidebar and the panel float over the page, so they start
 * closed there; back above it the sidebar docks open again. The root calls it from an effect on layout.overlayMode.
 */
let wasOverlay: boolean | null = null;
function followWidth(overlays: boolean): void {
  const before = wasOverlay;
  wasOverlay = overlays;
  if (overlays && before !== true) {
    batch(() => {
      sidebarOpen.set(false);
      if (before === false) panel.set(null);
    });
  } else if (!overlays && before === true) {
    sidebarOpen.set(true);
  }
}

/** The scrim's press: the sidebar and the panel that float over the page both close. */
function closeFloating(): void {
  batch(() => {
    sidebarOpen.set(false);
    panel.set(null);
  });
}

function openPalette(): void {
  if (!chromeVisible()) return;
  batch(() => {
    overlay.set("palette");
    paletteIndex.set(0);
    paletteQuery.set("");
  });
}

function closeOverlay(): void {
  overlay.set(null);
}

/** Whether the frame has a layer of its own for Esc to close. */
function dismissable(): boolean {
  return Boolean(overlay() || panel() || (overlayMode() && sidebarOpen()));
}

/** Esc: the topmost layer closes (a dialog, then the panel, then the floating sidebar). True when something closed. */
function dismiss(): boolean {
  if (overlay()) {
    closeOverlay();
    return true;
  }
  if (panel()) {
    panel.set(null);
    return true;
  }
  if (overlayMode() && sidebarOpen()) {
    sidebarOpen.set(false);
    return true;
  }
  return false;
}

/** The title-bar and sidebar "+": the start-a-return dialog for the branch's year, or why it cannot open. */
function startNewReturn(code?: string): void {
  if (!chromeVisible()) return;
  if (isFresh()) return void toast(FRESH_HINT);
  const b = branch();
  const t = taxpayer();
  if (!b || !t) return;
  if (t.taxpayer_type_confirmed === false) {
    go("profile", { edit: "taxpayer" });
    return void toast("Choose the taxpayer type before opening forms.");
  }
  if (!years().length) return void toast(`${b.name} has no tax year yet. Add one to choose the forms it files.`);
  const forms = yearForms();
  if (!forms.length) return void toast(`No forms for ${year()} yet. Choose them under Forms first.`);
  if (code && !forms.includes(code)) return void toast(`${t.name} does not file ${code} in ${year()}. Add it under Forms first.`);
  batch(() => {
    newReturn.set({ ...NEW_RETURN, code: code || forms[0] });
    overlay.set("new");
  });
}

function pickNewReturnForm(code: string): void {
  newReturn.set({ ...NEW_RETURN, code });
}

function pickNewReturnPeriod(period: number): void {
  newReturn.update((n) => ({ ...n, period }));
}

function pickNewReturnDate(date: string): void {
  newReturn.update((n) => ({ ...n, date, refused: "", saved: null }));
}

/**
 * Starts a return for the date, month or quarter New return asked for: the one already saved for it opens; else a new form
 * opens with it filled in, as the Form library's does once its period is typed. Where a day can have several (1606, 1706), the
 * dialog offers both.
 */
async function startReturn(tin: string, code: string, start: NonNullable<FormTarget["start"]>): Promise<void> {
  try {
    const found = await bir.screen_form_sample_period(tin, code, start, true);
    // The dialog was closed, or another form or date picked, while the host answered.
    const asked = newReturn();
    if (overlay() !== "new" || asked.code !== code || (start.date && asked.date !== start.date)) return;
    if (found.existing && found.opens) {
      const saved = { tin, code, year: found.opens.year, period: found.opens.period, returnKey: found.opens.key };
      if (found.existing.actions.includes("another")) return newReturn.update((n) => ({ ...n, saved }));
      openReturn(saved);
      return void toast(`Opened your saved ${found.existing.label} return.`);
    }
    const refused = found.refused;
    if (refused) return newReturn.update((n) => ({ ...n, refused }));
    const year = found.opens?.year ?? Number(start.year ?? String(start.date).slice(-4));
    openReturn({ tin, code, year, period: found.opens?.period ?? 0, mode: "sample", start });
  } catch (e) {
    toast(errorText(e), "triangle-alert");
  }
}

function setPaletteQuery(text: string): void {
  batch(() => {
    paletteQuery.set(text);
    paletteIndex.set(0);
  });
}

function setPaletteIndex(i: number): void {
  paletteIndex.set(i);
}

// ---------------------------------------------------------------- theme and prefs

function setThemePreference(pref: ThemePreference): void {
  themePref.set(pref);
  try {
    store.writeFor(`setting:${THEME_PREF_KEY}`, "set_setting", THEME_PREF_KEY, storedThemePreference(pref));
  } catch {
    /* the preference still applies for this run */
  }
  setColorScheme(pref);
}

function cycleTheme(): void {
  setThemePreference(nextThemePreference(themePref()));
}

function setPref<K extends keyof Prefs>(key: K, value: Prefs[K]): void {
  const next = { ...prefs(), [key]: value };
  prefs.set(next);
  writeLocal(KEYS.prefs, next);
}

// ---------------------------------------------------------------- notifications

/** How many new letters the bell lists; Mail has them all. */
const BELL_LETTERS = 7;

/** Every new letter that no return on this device tells of, the newest first; none while Mail is off. */
const newLetters = computed<Notification[]>(() => {
  if (!mailOn()) return [];
  const seen = readIds();
  const here = returnsByLetter(store.returns("filed") as ReturnRow[]);
  return bellLetters(store.mailLetters(), boxesOf(store.mailState(), store.taxpayers(), []), here).map((row) => {
    const id = `letter:${row.id}`;
    return {
      id,
      title: letterWords(row.letter).heading,
      sub: `New letter · ${whoOf(row)}`,
      icon: row.letter.test ? "flask-conical" : "mail",
      tone: row.letter.test ? "neutral" : "success",
      when: new Date(row.letter.received_at * 1000).toISOString().slice(0, 19).replace("T", " "),
      unread: !seen.has(id),
      letter: row.id,
    };
  });
});

/**
 * Submissions sent and confirmation emails received, newest first: the return's own status is the record. A send the worker only
 * simulated (`isDryRun`: a dry run, a practice account, a Buwiz test TIN) is a test send, not a submission: it says the host's one
 * sentence for it (`send.line`, send_state.rs `TEST_SENT_LINE`: "Test send: not filed. Nothing reached the BIR.").
 */
const notifications = computed<Notification[]>(() => {
  const seen = readIds();
  const items: Notification[] = [];
  for (const r of store.returns("filed") as ReturnRow[]) {
    const confirmed = r.status === "Confirmed" || r.status === "Paid";
    if (!confirmed && r.status !== "Submitted") continue;
    const id = `return:${r.id}:${confirmed ? "confirmed" : "submitted"}`;
    const who = r.branch_count > 1 ? `${r.taxpayer_name} · ${r.branch_name}` : r.taxpayer_name;
    const dry = !confirmed && isDryRun(r);
    const testLine = r.send?.stage === "test_sent" ? r.send.line : DRY_RUN_WORD;
    items.push({
      id,
      title: confirmed
        ? `BIR confirmed ${r.form_code} for ${r.period_label}`
        : dry
          ? `${r.form_code} for ${r.period_label}: ${testLine}`
          : `${r.form_code} for ${r.period_label} was submitted`,
      sub: confirmed
        ? `Confirmation email received · ${who}`
        : dry
          ? who
          : r.submitted_via_relay
            ? `Sent to the mock relay, not to BIR: no BIR email will come · ${who}`
            : `Waiting for BIR's confirmation email · ${who}`,
      icon: confirmed ? "circle-check" : dry ? "info" : "send",
      tone: confirmed ? "success" : "neutral",
      when: r.updated_at,
      unread: !seen.has(id),
    });
  }
  const letters = newLetters().slice(0, BELL_LETTERS);
  return letters.length === 0 ? items : [...items, ...letters].sort((a, b) => (a.when === b.when ? 0 : a.when < b.when ? 1 : -1));
});
const unreadCount = computed(() => notifications().filter((n) => n.unread).length);

function markAllRead(): void {
  const next = new Set(readIds());
  // The letters past the list too: they come up into it as the ones above them are opened.
  for (const n of [...notifications(), ...newLetters()]) next.add(n.id);
  readIds.set(next);
  writeLocal(KEYS.read, [...next]);
}

/** A notification is about a filed return or a new letter: read it, and show Filings, or the letter in Mail. */
function openNotification(id: string): void {
  const letter = notifications().find((n) => n.id === id)?.letter;
  const next = new Set(readIds());
  next.add(id);
  readIds.set(next);
  writeLocal(KEYS.read, [...next]);
  if (letter === undefined) go("filings");
  else go("mail", { letter });
}

// ---------------------------------------------------------------- polls

let eventChangeToken: string | null = null;

/**
 * Re-reads what the submission worker changes behind this app's back (by default POLL_KEYS: returns, their deadlines and yearly form
 * rows, background jobs; the Queued watch passes the wider WORKER_KEYS) and announces events that appeared since the last look.
 */
function pollEvents(keys: RegExp = POLL_KEYS): void {
  // While a lock is up nobody has signed in: another taxpayer's filing events must not toast onto the lock screen (the next person
  // to sign in hears of what is theirs on the next poll: knownEvents is only updated here).
  if (cloudLocked() || appLocked()) return;
  let refresh = true;
  if (keys === POLL_KEYS) {
    let token: string | null = null;
    try {
      token = dataChangeToken();
    } catch {}
    refresh = token === null || token !== eventChangeToken;
    eventChangeToken = token;
  }
  if (refresh) store.forgetWhere(keys);
  // A letter is no event of this device's returns: the bell's dot and Mail's count tell of it.
  const said = eventToast(takeFresh(knownEvents, notifications().filter((n) => n.letter === undefined)));
  if (said) toast(said.message, said.icon);
}

/** An assistant queued a filing on the account server: this computer uploads it. A missing grant leaves the row waiting. */
function pullDeviceFilings(): void {
  if (cloudLocked()) return;
  let note: { message: string; icon: string } | null = null;
  try {
    note = bir.pull_device_filings();
  } catch {
    return;
  }
  // The upload went on whoever is at the keyboard; what it says is for the person who signs in, not for the lock screen.
  if (note?.message && !appLocked()) toast(note.message, note.icon || "send");
}

/** The host checks for a release on its own thread; polling is how the prompt appears. */
function watchUpdate(): void {
  let next: UpdateStatus;
  try {
    next = bir.update_status();
  } catch {
    return;
  }
  const prev = updateStatus();
  if (prev && prev.phase === next.phase && prev.version === next.version && prev.message === next.message && prev.auto_download === next.auto_download) return;
  updateStatus.set(next);
}

/** A focus return validates the sign-in at most once a minute; a continuously open window validates at these bounds. */
export const ACCOUNT_VALIDATE_IDLE_MS = 5 * 60_000;
export const ACCOUNT_VALIDATE_QUEUED_MS = 60_000;
export const ACCOUNT_VALIDATE_FOCUS_MS = 60_000;
/** One validation waits on the host for at most this long: a hung `/me` call must not wedge the single-flight flag. */
export const ACCOUNT_VALIDATE_CALL_MS = 10_000;
const ACCOUNT_VALIDATE_TICK_MS = 5_000;
let accountValidateLast = 0;
let accountValidateRunning = false;
let accountValidateFlight = 0;

/**
 * One cheap `/me` validation of the stored sign-in. The host closes a server-ended session; the shell's ordinary
 * notice tick then puts the account gate up without a click. Nothing is read or written while a lock is in front.
 */
async function validateCloudAccount(minMs: number): Promise<void> {
  if (!chromeVisible() || cloudLocked() || appLocked() || accountValidateRunning) return;
  const now = Date.now();
  const elapsed = now - accountValidateLast;
  // A backward clock step makes the elapsed time negative, which is always under the floor: validation would mute
  // until the clock caught up. Negative elapsed wall time is no evidence of freshness, so the sign-in validates.
  if (minMs > 0 && elapsed >= 0 && elapsed < minMs) return;
  accountValidateLast = now;
  accountValidateRunning = true;
  const flight = ++accountValidateFlight;
  // A host call that never settles cannot be cancelled, but it must not wedge validation: past the call bound the
  // flight is abandoned — its late finish no longer touches the flag — and the next due validation may start. The
  // timer measures the call's own real time, never the wall clock, so a clock step cannot abandon a healthy call.
  setTimeout(() => {
    if (accountValidateFlight === flight && accountValidateRunning) {
      accountValidateRunning = false;
      store.logScreen("warn", `account validation: the host did not answer in ${ACCOUNT_VALIDATE_CALL_MS / 1000} seconds; validation goes on`);
    }
  }, ACCOUNT_VALIDATE_CALL_MS);
  try {
    await bir.cloud_account_refresh();
  } catch (error) {
    store.logScreen("warn", `account validation: ${errorText(error)}`);
  } finally {
    if (accountValidateFlight === flight) accountValidateRunning = false;
  }
}

/** The window came back to the foreground or focus: validate this focus return inside the one-minute focus floor. */
export function validateCloudAccountOnFocus(): void {
  void validateCloudAccount(ACCOUNT_VALIDATE_FOCUS_MS);
}

/** The idle account-validation bound: five minutes signed in, one minute while a send is Queued. */
export function startAccountValidationWatch(tickMs = ACCOUNT_VALIDATE_TICK_MS): () => void {
  return startPolls(
    [{
      name: "account-validation",
      every: tickMs,
      first: tickMs,
      run: () => validateCloudAccount(queuedKey() !== "" ? ACCOUNT_VALIDATE_QUEUED_MS : ACCOUNT_VALIDATE_IDLE_MS),
    }],
    (name, error) => store.logScreen("warn", `poll ${name}: ${errorText(error)}`),
  );
}

/** The most the server-ending poll waits for the focused edit's save before it acknowledges and reads "ended". */
const SERVER_ENDING_SAVE_CAP_MS = 2500;

/**
 * The server-ending and server-ended generations, consumed by the shared shell on every platform. The 250 ms default is
 * deliberate: the host allows 3 s after posting an ending, so even a just-missed tick leaves 2.75 s for the 2.5 s save cap.
 */
export function startServerEndedNoticeWatch(tickMs = 250, capMs = SERVER_ENDING_SAVE_CAP_MS): () => void {
  const watcher = `shell-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;
  // No seeding: an ending this watch has not answered is unsaved typing, whenever it was posted — a watch mounted
  // after the posting still saves across it and answers it, so the host's wait never runs its full grace for want
  // of the acknowledgement, and the keystrokes are never dropped behind a seed. The notice counts per process,
  // so zero can only precede generations this process really posted. The ended generation starts at zero for the
  // same reason: an end this watch never processed still wants the gate checked — a dead session locks even across
  // a remount, and a valid re-sign-in answers the gate check with unlocked.
  let endingSeen = 0;
  let endedSeen = 0;
  const stop = startPolls(
    [{
      name: "server-ended-notice",
      every: tickMs,
      first: tickMs,
      run: async () => {
        // The notice verbs refuse while the room is locked (shell-only): behind the lock there is nothing left
        // to save or to end, so the poll skips them rather than warning every tick. A taxpayer session's room
        // refuses them too — the handshake is the owner's, and the client's shell has no side in it — so the
        // poll sits out a client room instead of logging the refusal four times a second.
        if (cloudLocked() || appLocked() || isClientSession()) return;
        const ending = bir.cloud_account_server_ending_notice(watcher);
        if (ending !== endingSeen) {
          endingSeen = ending;
          try {
            if (chromeVisible() && !cloudLocked() && !appLocked()) {
              let timer: ReturnType<typeof setTimeout> | undefined;
              const cap = new Promise<"capped">((done) => {
                timer = setTimeout(() => done("capped"), capMs);
              });
              const finished = saveNowDetailed().then((r) => (r.ok ? ("finished" as const) : r));
              const raced = await Promise.race([finished, cap]);
              if (raced === "capped") {
                // The close moves on now: its generation bump lands here, before the acknowledgement releases the
                // host — not in lockCloud on a later tick — so the still-running save is already stale when it
                // resolves and writes nothing, in the closing room or the one a re-sign-in reopens. Never silent:
                // what was typed and not saved is said before the gate comes up.
                bumpRoomGeneration();
                store.logScreen("warn", `server-ending save: still running after ${capMs / 1000} seconds; the close moved on`);
                toast("The server ended the session before the last keystrokes finished saving.", "triangle-alert");
              } else if (raced !== "finished") {
                for (const failure of raced.failures) {
                  store.logScreen("warn", `server-ending save refused: ${failure}`);
                }
                toast("The server ended the session with edits it could not save.", "triangle-alert");
              }
              clearTimeout(timer);
            }
          } catch (error) {
            store.logScreen("warn", `server-ending save: ${errorText(error)}`);
          } finally {
            bir.cloud_account_server_ending_save_done(watcher, ending);
          }
        }
        const ended = bir.cloud_account_server_ended_notice();
        if (ended !== endedSeen) {
          endedSeen = ended;
          // A remounted watch first meets every end that preceded it. The host's gate is the authority for whether
          // that end still names the current sign-in: a valid re-sign-in since then must not be locked out again.
          let hostUnlocked = false;
          try {
            hostUnlocked = bir.cloud_account_gate().unlocked;
          } catch (_) {
            hostUnlocked = false;
          }
          if (!cloudLocked() && !hostUnlocked) lockCloud();
        }
      },
    }],
    (name, error) => store.logScreen("warn", `poll ${name}: ${errorText(error)}`),
  );
  return () => {
    stop();
    // The registration goes with the unmount: a shell that never mounts again must not stay armed
    // on the host's next end. Best-effort — the room may already be locked or closing.
    try {
      bir.cloud_account_server_ending_unwatch(watcher);
    } catch (_) {
      // the freshness window forgets it instead
    }
  };
}

/** How often the lists are read again while a return is Queued (instead of the events poll's 30 s). */
export const QUEUED_POLL_MS = 3000;
/** How long after the Queued set last changed (or a queue action) the watch keeps its fast pace. */
export const QUEUED_FAST_MS = 30_000;

/** The watch's pace: first look, tick, fast phase duration and slow re-read interval. A test shortens them. */
export interface QueuedTiming {
  firstMs: number;
  tickMs: number;
  fastMs: number;
  slowMs: number;
}

/** The ids of the Queued returns in the cached filed list (read now when it was dropped), as one sorted text; "" for none. Always "" behind a lock: nothing is read for nobody. */
function queuedKey(): string {
  if (!chromeVisible() || cloudLocked() || appLocked()) return "";
  return untracked(() => store.returns("filed"))
    .filter((r) => r.status === "Queued")
    .map((r) => r.id)
    .sort((a, b) => a - b)
    .join(",");
}

/**
 * One look of the Queued watch. It does nothing until the frame is shown (booted, the account and owner gates open,
 * first-run setup done, no sign-in in front). With a return Queued it reads the worker's lists (WORKER_KEYS) on each look for fastMs after the Queued set last
 * changed or a queue action was made; a return that stays Queued (the worker is off, SFTP is down, the computer is offline) is then
 * read every slowMs even when the normal events poll is disabled. A change in the set, a new queue
 * action, or the frame coming back from a lock starts the fast phase again.
 */
function queuedLook(fastMs: number, slowMs: number): () => void {
  let seen = "";
  let changedAt = 0;
  let lastReadAt = 0;
  return () => {
    if (!chromeVisible()) {
      seen = "";
      return;
    }
    const queued = queuedKey();
    const now = Date.now();
    if (queued !== seen) {
      seen = queued;
      changedAt = now;
    }
    changedAt = Math.max(changedAt, store.lastQueueAction());
    if (queued !== "" && (now - changedAt < fastMs || now - lastReadAt >= slowMs)) {
      lastReadAt = now;
      pollEvents(WORKER_KEYS);
    }
  };
}

/**
 * The submission worker sends a Queued return within a second or two and tells nobody, so Filings and Home would say Queued until
 * something else moved the cache (the old app relied on its 30 s events poll, and a refused Cancel queue). While any return is Queued
 * the worker's lists are read every 3 s (for about 30 s after the Queued set last changed, then every 30 s), in the dev
 * environment too (where the other polls wait for BIR_SHELL_POLL=1). The root starts it and calls the returned function on unmount.
 */
export function startQueuedWatch(timing: Partial<QueuedTiming> = {}): () => void {
  const t: QueuedTiming = { firstMs: 1000, tickMs: QUEUED_POLL_MS, fastMs: QUEUED_FAST_MS, slowMs: POLL.events, ...timing };
  return startPolls(
    [{ name: "queued", every: t.tickMs, first: t.firstMs, run: queuedLook(t.fastMs, t.slowMs) }],
    (name, error) => store.logScreen("warn", `poll ${name}: ${errorText(error)}`),
  );
}

/** How long after the frame is first shown the form library is built (the first screen has been drawn by then). */
export const WARM_DELAY_MS = 600;

/**
 * Builds the form library's index once (a sync host call: about a second in a debug build), WARM_DELAY_MS after the frame is first
 * shown, so the first visit to the Form library, the palette's forms and New return do not pay for it. It waits for the frame: not
 * before boot, and not behind the account gate, first-run setup or the sign-in screen, where the build would freeze the window while
 * someone types. Call it where an effect can live (the root). Returns the function that cancels it.
 */
export function warmLibrary(): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let started = false;
  effect(() => {
    // Always read it, so the effect hears of every lock and unlock (a read skipped by an early return would end the subscription).
    const shown = chromeVisible();
    if (started || !shown) return;
    started = true;
    timer = setTimeout(() => {
      timer = undefined;
      // Locked again within the delay: wait for the next time the frame shows.
      if (!chromeVisible()) {
        started = false;
        return;
      }
      try {
        store.screenIndex();
      } catch {
        // The index is asked for again where it is used; the store logs a failure.
      }
    }, WARM_DELAY_MS);
  });
  return () => {
    started = true;
    if (timer !== undefined) clearTimeout(timer);
  };
}

/** One run of each poll that can toast, for a fixture that plays a poll at a chosen moment (the app's own runs are startPolling's). */
export const pollSteps = { events: (): void => pollEvents(), deviceFilings: (): void => pullDeviceFilings(), queued: (): void => (queuedKey() !== "" ? pollEvents(WORKER_KEYS) : undefined) };

/** Starts the three polls; the root calls it on mount and the returned function on unmount. */
export function startPolling(): () => void {
  return startPolls(
    [
      { name: "events", every: POLL.events, run: pollEvents },
      { name: "device-filings", every: POLL.deviceFilings, run: pullDeviceFilings },
      { name: "update", every: POLL.update, first: 500, run: watchUpdate },
    ],
    (name, error) => store.logScreen("warn", `poll ${name}: ${errorText(error)}`),
  );
}

// ---------------------------------------------------------------- session (the seam for wave 4)

/** Nobody can sign back in without a code: with no admin code a taxpayer-less session cannot lock. */
function endSession(message: string | undefined, keepClientBit: boolean, ownerLockAlreadyProven = false): void {
  const s = session();
  // Asked of the host now: a read that fails locks anyway (the lock screen says why and offers Retry), never opens.
  // Client sign-in starts from the owner lock itself, so that page's existence is already the proof of a PIN.
  if (!ownerLockAlreadyProven && s.kind !== "taxpayer" && readAccess() === false) {
    toast("With no device PIN there is nothing to sign back in with.", "lock");
    return;
  }
  // The focused amount is part of the session being put away: leave it now, as quitting or navigating does, before the lock hides the page.
  formUi.leaveFocused();
  clientSignInEntry.set(false);
  restoreOwnerSessionAfterClientEntry = false;
  lockedFrom = s;
  // What the last person queued is read no more: the re-reads of a queue action end with the session they were for.
  store.cancelRereads();
  // The persisted client record is not a frame bit: a sign-out or lock never clears it.
  // Only a verified owner proof in the host can clear it, so this path deliberately asks nothing.
  void keepClientBit;
  batch(() => {
    session.set({ kind: "open" });
    panel.set(null);
    overlay.set(null);
    appLocked.set(true);
  });
  // What the last person was told stays with them: no toast outlives the session onto the lock screen.
  dismissToast();
  sessionChanged();
  store.bump();
  applyScope();
  if (message) toast(message, "log-out");
}

/** Sign-in succeeded (wave 4's sign-in screens call it): a different person starts from Home, with nothing of the last session. */
function startSession(next: Session, hostRecordWritten = false): boolean {
  const verifiedClient = next.kind === "taxpayer" && hostRecordWritten;
  if (!verifiedClient && !ownerProven()) return false;
  const same = lockedFrom !== null && lockedFrom.kind === next.kind && (lockedFrom as { root?: string }).root === (next as { root?: string }).root;
  const taxpayer = next.kind === "taxpayer";
  clientSessionRefusal.set(null);
  batch(() => {
    clientSignInEntry.set(false);
    restoreOwnerSessionAfterClientEntry = false;
    session.set(next);
    appLocked.set(false);
    clientSignOutBehindOwnerLock.set(false);
  });
  lockedFrom = null;
  sessionChanged();
  store.bump();
  applyScope();
  if (next.kind === "taxpayer") {
    const t = store.taxpayers().find((taxpayer) => taxpayer.tin_root === next.root);
    batch(() => {
      selRoot.set(next.root);
      if (!same || !t || !t.branches.some((b) => b.code === selCode())) selCode.set(t?.branches[0]?.code ?? null);
    });
    saveSelection();
  }
  if (!same) {
    batch(() => {
      history.set([]);
      forward.set([]);
      route.set({ view: "home", params: {}, seq: ++seq });
      panel.set(null);
      overlay.set(null);
    });
  }
  return true;
}

function lockApp(): void {
  // Read the room gate now: the first-launch signal starts false before any room exists. An
  // older-data page hides the chrome but is still an unlocked owner session, so the key must lock it.
  readOwnerGate();
  if (ownerLockApplies()) {
    lockOwnerNow();
    return;
  }
  if (!chromeVisible()) return;
  endSession(undefined, true);
}

function logOut(): void {
  readOwnerGate();
  if (ownerLockApplies() && session().kind !== "taxpayer") {
    lockOwnerNow();
    return;
  }
  if (ownerLockApplies() && session().kind === "taxpayer") {
    // Lock the room before the client session is cleared; the signed-out page is only a way back, never an open room.
    formUi.leaveFocused();
    let hostLocked = false;
    try {
      hostLocked = bir.lock_now();
    } catch {
      hostLocked = true;
    }
    if (hostLocked) clientSignOutBehindOwnerLock.set(true);
    endSession("Signed out.", false);
    if (hostLocked) setOwnerGate(readOwnerGate());
    // A sign-in after Log out starts from Home, whoever signs in.
    lockedFrom = null;
    return;
  }
  endSession("Signed out.", false);
  // A sign-in after Log out starts from Home, whoever signs in.
  lockedFrom = null;
}

/** Computer setup changed (Settings): the admin moved, so the old session ends and nobody keeps their place. */
function signOutAfterSetupChange(): void {
  endSession(deviceCopy("Computer setup changed. Sign in as the admin with the new owner's PIN or the help desk PIN."), false);
  lockedFrom = null;
}

/** Tells the host so the menu bar matches the window. No-op when unchanged; a host that cannot is asked again next time. */
function syncShellChrome(open: boolean): void {
  if (shellChromeSent === open) return;
  shellChromeSent = open;
  try {
    bir.shell_set_chrome(open);
  } catch {
    shellChromeSent = null;
  }
}

// ---------------------------------------------------------------- start (boot and the dev route)

function runStartRoute(raw: string): void {
  const steps = parseStart(raw);
  const routeParams = Object.fromEntries(steps.filter(({ key }) => key !== "view").map(({ key, value }) => [key, value]));
  for (const { key, value } of steps) {
    if (key === "tp") selectTaxpayer(value, { quiet: true });
    else if (key === "branch") selectBranch(value);
    else if (key === "theme") setThemePreference(parseThemePreference(value));
    else if (key === "view" && value === "lockdebug") go("lockdebug", routeParams);
    else if (key === "view" && (isViewName(value) || value === "cron_tasks")) go(value as ViewName);
    else if (key === "section") go("settings", { section: value });
    else if (key === "panel") togglePanel(value === "notifs" ? "notifs" : "profile");
    else if (key === "palette") {
      openPalette();
      setPaletteQuery(value);
    } else if (key === "compact") {
      // Compact form sections for this run only; Settings is what saves it.
      prefs.set({ ...prefs(), compactFormNav: value !== "0" });
    } else if (key === "form") {
      const f = parseStartForm(value);
      const b = branch();
      if (f && b) openReturn({ tin: b.tin, code: f.code, year: f.year, period: f.period, returnKey: f.key });
    } else accessSteps?.(key, value);
  }
}

function rereadDatabaseRecoveryNotice(): void {
  databasePath = store.systemInfo().database_path ?? "";
  let recoveryCopy: string | null = null;
  try {
    recoveryCopy = databasePath ? recoveredDatabaseNotice(databasePath) : null;
  } catch {
    recoveryCopy = null;
  }
  databaseRecoveryCopy.set(recoveryCopy);
}

/** What the app keeps (theme, selection, Recent, read notifications, prefs), and whether sign-in comes first: read once the account gate is open. */
async function loadKept(start?: string): Promise<void> {
  keptLoaded = true;
  // The permanent failure note's once-per-account memory is kept per room like everything else (I4).
  loadMigrationNoteShown();
  // Anything read before the frame mounted (a computed made at import, a fixture's own writes) is read again.
  store.bump();
  rereadDatabaseRecoveryNotice();
  themePref.set(themePreferenceFromStart(start) ?? parseThemePreference(store.setting(THEME_PREF_KEY)));
  setColorScheme(themePref());
  const stored = await readLocal<{ root?: string | null; code?: string | null }>(KEYS.selection, {});
  batch(() => {
    selRoot.set(stored.root || null);
    selCode.set(stored.code || null);
  });
  // An entry always has a text id (one written with a number by an earlier build is rebuilt).
  recent.set(loadRecent(await readLocal<unknown>(KEYS.recent, [])));
  // First run against this database: what already happened is not news.
  const storedRead = await readLocal<string[] | null>(KEYS.read, null);
  const ids = storedRead ?? [...notifications(), ...newLetters()].map((n) => n.id);
  readIds.set(new Set(ids));
  if (!storedRead) writeLocal(KEYS.read, ids);
  knownEvents = new Set(notifications().map((n) => n.id));
  prefs.set({ showRecent: true, compactFormNav: false, ...(await readLocal<Partial<Prefs>>(KEYS.prefs, {})) });
  applyScope();
  // The admin has a PIN or an authenticator: the sign-in screen comes first (old initAuth). With none, nobody can lock anyone out.
  // Asked of the host directly: the app opens only on its clear "no code"; a read that fails keeps it locked (accessError).
  appLocked.set(readAccess() !== false);
}

/** The dev route boot() was given, run once the account gate is open. */
let bootStart: string | undefined;
let startParsed: { raw: string | undefined; params: Readonly<Record<string, string>> } | null = null;

/**
 * The dev start route's steps as key -> value (the last of a repeated key wins), for the screens that take a start key of their
 * own (Library reads `scope`). Read-only and fixed once boot() has the route; empty with none. The frame acts on the keys it
 * knows; every other key is only listed here, and a screen that does not know a key ignores it.
 */
function startParams(): Readonly<Record<string, string>> {
  if (startParsed === null || startParsed.raw !== bootStart) {
    startParsed = { raw: bootStart, params: Object.freeze(Object.fromEntries(parseStart(bootStart).map((step) => [step.key, step.value]))) };
  }
  return startParsed.params;
}

/**
 * Asks the host whether the Buwiz account gate is open; if so loads what the app keeps (loadKept), then shows the frame (or
 * what stands in front of it: the gate, first-run setup, sign-in). Idempotent. `start` is the dev route (App.tsx passes
 * BIR_SHELL_START): "tp=<root>;branch=<code>;theme=dark;view=library;panel=profile;palette=<text>;form=2551Q/2026/3".
 * `firstRun`: first-run setup stands in front of the frame while the database has no access mode (the shipped app).
 * The route is honoured only where the door reports a test environment (its access steps take PINs and keys); `testEnvironment`
 * is for a test of that rule.
 */
type AccountOpenOutcome = "unlocked" | "waiting" | "stopped";
let accountOpenTimer: ReturnType<typeof setInterval> | null = null;
let accountOpenStepRunning = false;
let initialAccountOpen = false;

function stopAccountOpenPoll(): void {
  if (accountOpenTimer !== null) clearInterval(accountOpenTimer);
  accountOpenTimer = null;
}

/** The gate first, then the migration state: the two reads together are one account-open poll. */
function readAccountOpen(): { unlocked: boolean; kind: MigrationPage["kind"] } {
  let unlocked = false;
  try {
    unlocked = bir.cloud_account_gate().unlocked;
  } catch (error) {
    gateError.set(errorText(error));
  }
  rereadMigration();
  return { unlocked, kind: migrationPage()?.kind ?? "none" };
}

/** The host committed the account open: reload what the new room keeps, then unlock. */
async function accountOpened(start?: string): Promise<void> {
  stopAccountOpenPoll();
  gateError.set(null);
  const wasLocked = cloudLocked();
  const owner = readOwnerGate();
  setOwnerGate(owner);
  if (owner !== "open") {
    unlockCloudGate();
    if (owner === "locked") ownerUnlockOffered.update((n) => n + 1);
    return;
  }
  try {
    if (!keptLoaded) {
      await loadKept(start);
      // Unlocked only once loadKept has succeeded: a throw leaves the gate up, so the admin PIN or
      // authenticator screen is never skipped. The unlock comes before the start route: openPalette
      // and togglePanel refuse while the frame is locked, so a route that runs first is lost.
      unlockCloudGate();
      // At the first synchronous boot unlock the route runs after booted, as before A3a: fixture effects
      // that sign a session in when booted first fire must not erase it. A later commit is already after boot.
      if (start && !initialAccountOpen) runStartRoute(start);
    } else {
      if (wasLocked) {
        sessionChanged();
        // I4 (§A.6): loadKept runs again for every room. It re-reads databasePath after the room opened,
        // so Recent, the selection and read notifications are read and written under the new room's path.
        await loadKept();
      }
      unlockCloudGate();
      store.bump();
    }
    for (const hook of accountOpenHooks) hook();
  } catch (error) {
    gateError.set(errorText(error));
    throw error;
  }
}

async function accountOpenStep(): Promise<AccountOpenOutcome> {
  if (accountOpenStepRunning) return "waiting";
  accountOpenStepRunning = true;
  try {
    const read = readAccountOpen();
    if (read.unlocked) {
      await accountOpened(bootStart);
      return "unlocked";
    }
    lockCloudGate();
    if (read.kind === "opening" || read.kind === "moving") return "waiting";
    // The gate and migration reads are not one host transaction: the commit may land between them,
    // whatever the migration read answered. Re-read the gate once before stopping the poll, or that
    // commit is never seen and the gate stays over an open account.
    let unlockedNow = false;
    try {
      unlockedNow = bir.cloud_account_gate().unlocked;
    } catch (error) {
      gateError.set(errorText(error));
    }
    if (unlockedNow) {
      await accountOpened(bootStart);
      return "unlocked";
    }
    // Blocked states keep their migration page; none is the ordinary sign-in page. Neither is polled further.
    stopAccountOpenPoll();
    return "stopped";
  } finally {
    accountOpenStepRunning = false;
  }
}

/** Read the account-open state now, then about once a second while the host says opening or moving. */
async function watchAccountOpen(): Promise<AccountOpenOutcome> {
  const outcome = await accountOpenStep();
  if (outcome === "waiting" && accountOpenTimer === null) {
    accountOpenTimer = setInterval(() => void accountOpenStep(), 1000);
  }
  return outcome;
}

export function boot(requested?: string, opts: { firstRun?: boolean; testEnvironment?: boolean } = {}): Promise<void> {
  bootPromise ??= (async () => {
    watchMigrationBehindOwnerLock();
    const start = allowedStart(requested, opts.testEnvironment ?? doorStatus().testEnvironment);
    FIRST_RUN_GATE.set(opts.firstRun === true);
    bootStart = start;
    initialAccountOpen = true;
    rereadDatabaseRecoveryNotice();
    let outcome: AccountOpenOutcome;
    try {
      outcome = await watchAccountOpen();
    } finally {
      initialAccountOpen = false;
    }
    if (outcome !== "unlocked") {
      // Nothing that names a taxpayer is read until the device flow is approved; the theme follows the route or the system.
      themePref.set(themePreferenceFromStart(start) ?? "system");
      setColorScheme(themePref());
    }
    booted.set(true);
    if (outcome === "unlocked" && start) runStartRoute(start);
  })();
  return bootPromise;
}

/**
 * The Buwiz account approved this computer (the gate's device flow, or Settings › Account): the host begins the session open
 * and the page follows its commit. False, with the host's reason on the gate, when opening it refused.
 */
async function finishUnlock(): Promise<boolean> {
  try {
    bir.cloud_account_session_opened();
  } catch (error) {
    batch(() => {
      gateError.set(errorText(error));
      lockCloudGate();
    });
    return false;
  }
  gateError.set(null);
  await watchAccountOpen();
  return true;
}

/** What runs each time the account room's open is committed: account data that belongs in the room can be pulled then. */
const accountOpenHooks: (() => void)[] = [];

/** Hears every committed account-room open (launch restore, sign-in and owner proof). Answers the unsubscription. */
function onAccountOpen(hook: () => void): () => void {
  accountOpenHooks.push(hook);
  return () => {
    const at = accountOpenHooks.indexOf(hook);
    if (at >= 0) accountOpenHooks.splice(at, 1);
  };
}

/** What runs each time the account gate comes back (lockCloud): the sign-in flow starts over on its first page. */
const cloudLockHooks: (() => void)[] = [];

/** Hears every lockCloud, before the gate shows (screens/auth/signInFlow.ts puts the sign-in back on its first page). */
function onCloudLock(hook: () => void): void {
  cloudLockHooks.push(hook);
}

/**
 * Signed out of the Buwiz account (the host already dropped the refresh token), or Settings' Sign in: the account gate comes
 * back, on its first page, whichever way it was asked for (the menu's Sign Out, Settings).
 */
function lockCloud(): void {
  stopAccountOpenPoll();
  try {
    bir.cloud_account_session_closed();
  } catch {
    // The host already locked the process.
  }
  rereadMigration();
  // The focused amount is part of the frame the account gate hides: leave it before the gate can take the keys.
  formUi.leaveFocused();
  batch(() => {
    for (const hook of cloudLockHooks) hook();
    gateError.set(null);
    lockCloudGate();
  });
  store.cancelRereads();
  dismissToast();
  // I4: the room is closed, so the kept values have no database path — storageKey answers null while
  // it is empty, and nothing is read or written between rooms.
  databasePath = "";
  ownerLockApplies.set(false);
  setOwnerGate("checking");
  pinIsSetSeen.set(false);
  databaseRecoveryCopy.set(null);
  clientSignInEntry.set(false);
  restoreOwnerSessionAfterClientEntry = false;
  // The gate is a stranger boundary: whoever signs in next — another account, another person — starts
  // from Home, never in the last account's frame. The owner-lock resume (lockedFrom) is a room feature
  // and must not survive the room closing. The generation bump drops every move still queued behind the
  // before-leave hooks: those moves were asked for inside the session that just ended.
  sessionGeneration += 1;
  bumpRoomGeneration();
  lockedFrom = null;
  batch(() => {
    history.set([]);
    forward.set([]);
    route.set({ view: "home", params: {}, seq: ++seq });
    panel.set(null);
    overlay.set(null);
    selYear.set(null);
  });
  sessionChanged();
}

function answerOwnerBiometricOffer(yes: boolean): void {
  const finish = () => {
    biometricOffer.set(null);
    void ownerPinAccepted();
  };
  if (!yes) {
    finish();
    return;
  }
  void answerBiometricOffer(true).finally(finish);
}

// ---------------------------------------------------------------- the public handle

/** The app state for the frame and for screens: read-only accessors, and the actions that change them. */
export const app = {
  // Where the app is.
  booted: readOnly(booted),
  /** The route as navigated (a taxpayer view stays named while no taxpayer exists; `view` is what shows). */
  route: readOnly(route),
  /** The view that shows. */
  view,
  /** Mail is switched on for this account: its row, its tab and its page are there. */
  mailOn,
  /** How many of its letters nobody here has read. */
  mailNew: (): number => store.mailState().new_count,
  params: (): ViewParams => route().params,
  canBack: () => lastAlive(history()) >= 0,
  /** The page Back would show (a header names it, a sub-page asks whether its parent is there); null when there is none. */
  previous: (): Route | null => history()[lastAlive(history())]?.route ?? null,
  canForward: () => lastAlive(forward()) >= 0,
  // Selection.
  taxpayers: () => store.taxpayers(),
  taxpayer,
  branch,
  isFresh,
  taxpayersUnread,
  years,
  year,
  yearForms,
  templates,
  branchFor,
  // Layers.
  sidebarOpen: readOnly(sidebarOpen),
  panel: readOnly(panel),
  lastPanel: readOnly(lastPanel),
  overlay: readOnly(overlay),
  newReturn: readOnly(newReturn),
  paletteQuery: readOnly(paletteQuery),
  paletteIndex: readOnly(paletteIndex),
  // Layout (from the window's width).
  layout: { narrow, overlayMode, sidebarDocked, panelDocked, mainWidth },
  // Preferences, Recent, notifications, theme.
  recent: readOnly(recent),
  prefs: readOnly(prefs),
  themePref: readOnly(themePref),
  notifications,
  unreadCount,
  systemNotificationWithdrawals,
  // Session and the gate.
  session: readOnly(session),
  appLocked: readOnly(appLocked),
  cloudLocked: readOnly(cloudLocked),
  ownerGate: readOnly(ownerGate),
  ownerLockApplies: readOnly(ownerLockApplies),
  ownerProven,
  ownerUnlockOffered: readOnly(ownerUnlockOffered),
  ownerUnlockSucceeded: readOnly(ownerUnlockSucceeded),
  pinIsSet: readOnly(pinIsSet),
  ownerLockFace,
  /** The host has already accepted an owner proof outside the lock page: reload and enter the open account. */
  ownerPinAccepted,
  biometricOffer: readOnly(biometricOffer),
  answerOwnerBiometricOffer,
  lockOwnerNow,
  /** Why the access state could not be read (the lock screen shows it with Retry), or null. */
  accessError: readOnly(accessError),
  clientSessionRefusal: readOnly(clientSessionRefusal),
  clientSignInEntry: readOnly(clientSignInEntry),
  clientSignOutBehindOwnerLock: readOnly(clientSignOutBehindOwnerLock),
  ownerPinLockAvailable,
  backToOwnerPin,
  retryAccess,
  /** Whether the admin has a PIN or an authenticator, asked of the host now: null when it could not say. Never the cached read. */
  adminCodeNow: readAccess,
  /** The agent host refuses while true (the Buwiz gate, the sign-in lock, not booted); read by the root and the agent bridge. */
  agentLocked,
  syncAgentAccess,
  /** Why the account gate cannot open, or null. */
  gateError: readOnly(gateError),
  /** First-run setup's step ("choose" | "helpdesk-pin" | "helpdesk-key"); pending is "solo" while Just me types its first taxpayer, "helpdesk" until the recovery key is written down. */
  setup: readOnly(setup),
  /** First-run setup is on for this run (the shipped app). */
  firstRun: readOnly(FIRST_RUN_GATE),
  needsSetup,
  chromeVisible,
  isAdmin,
  isHelpdesk,
  adminHasCode,
  canAddTaxpayer,
  isClientSession,
  authState,
  updateStatus: readOnly(updateStatus),
  // Actions.
  go,
  replace,
  back,
  forward: forwardOne,
  settled,
  flushLeaveHooks,
  beforeLeave,
  onSessionChange,
  quit,
  endRun,
  retarget,
  startParams,
  openReturn,
  openProfile,
  openTaxpayer,
  openBranch,
  openRecent: (r: RecentEntry) => openReturn(recentOpenOptions(r)),
  selectTaxpayer,
  selectBranch,
  selectYear,
  toggleSidebar,
  togglePanel,
  toggleRightPanel,
  closePanel,
  closeFloating,
  followWidth,
  openPalette,
  closeOverlay,
  dismiss,
  dismissable,
  startNewReturn,
  pickNewReturnForm,
  pickNewReturnPeriod,
  pickNewReturnDate,
  startReturn,
  setPaletteQuery,
  setPaletteIndex,
  setThemePreference,
  cycleTheme,
  setPref,
  pushRecent,
  bumpRecent: bumpRecentReturn,
  remapRecent,
  markAllRead,
  openNotification,
  lockApp,
  logOut,
  endSession,
  startSession,
  setAppLocked: (locked: boolean) => appLocked.set(locked),
  setCloudLocked: (locked: boolean) => (locked ? lockCloudGate() : unlockCloudGate()),
  setSetup: (pending: string | null, step: string) => setup.set({ pending, step }),
  setGateError: (message: string | null) => gateError.set(message),
  finishUnlock,
  watchAccountOpen,
  lockCloud,
  onCloudLock,
  onAccountOpen,
  signOutAfterSetupChange,
  /** The sign-in and setup screens' dev start-route steps (keys the frame does not know). */
  setAccessSteps: (run: ((key: string, value: string) => void) | null) => {
    accessSteps = run;
  },
  /** The quarantined database copy the durable notice names, or null. */
  databaseRecoveryCopy: readOnly(databaseRecoveryCopy),
  openRecoveredDatabaseFolder: () => {
    const copy = databaseRecoveryCopy();
    if (!copy) return;
    try {
      let target = copy.split(String.fromCharCode(10))[0];
      if (copy.startsWith("A database copy exists")) {
        const cut = Math.max(databasePath.lastIndexOf("/"), databasePath.lastIndexOf("\\"));
        target = cut > 0 ? databasePath.slice(0, cut) : databasePath;
      }
      revealInFolder(target);
    } catch (error) {
      toast(errorText(error), "triangle-alert");
    }
  },
  dismissRecoveredDatabaseNotice: () => {
    if (!databasePath) return;
    try {
      clearRecoveredDatabaseNotice(databasePath);
      databaseRecoveryCopy.set(null);
    } catch (error) {
      toast(errorText(error), "triangle-alert");
    }
  },
  syncShellChrome,
  toast,
};
