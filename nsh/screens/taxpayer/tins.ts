// The account's TIN statuses on screen (D2: relay-filing, tracking eBIRForms/eBIRForms#299): one owner of the list the
// host's account_tins answers, the refresh points the product sets, and the Activate flow. The chips themselves are in
// TinChip.tsx. Never on a timer: the list is asked at start, when the app becomes active, at Queue (max_age 0), after
// Activate or a return from the account site; screens otherwise read with max_age 60.
// TODO(account_tins_cache): keep the last list in the room file so an offline start shows it; that needs the
// account-room work in flight elsewhere, so this PR reads memory only.
import { signal } from "nsh";
import type { TinStatusList, TinStatusRow } from "../../bir";
import { bir } from "../../bir";
import { errorText } from "../../lib/errors";
import { store } from "../../shell/store";

const list = signal<TinStatusList | null>(null);
const error = signal<string | null>(null);
/** The 14-digit TINs whose Activate request is running. */
const activating = signal<string[]>([]);
/** The 14-digit TINs whose Ask-to-file request is running. */
const asking = signal<string[]>([]);
/** The refusal sentence of the last Activate or Ask, keyed by the 14-digit TIN, until a retry, a Dismiss or a new owner clears it. */
const refusals = signal<Record<string, string>>({});
let inFlight: { promise: Promise<TinStatusList | null>; maxAge: number; owner: string | null; changeGen: number } | null = null;
/** Reads started so far: only the newest may land its answer, its owner and its error. Verified boundary: the
 * tins.test.tsx owner-switch test (an older read answering after a newer one started changes nothing the chips show)
 * and the gate tests' overlapping reads. */
let readGen = 0;
/** Account-list writes made through this module. A read started before one can carry the pre-write truth, so it is never joined after it. */
let changeGen = 0;

/** The list as last read, or null when there is none yet (never read, signed out, unreadable). */
export function tinsList(): TinStatusList | null {
  const kept = list();
  return listIsCurrentOwners() ? kept : null;
}

/** Why there is no list (signed out, offline with no list, the server's refusal), or null. */
export function tinsError(): string | null {
  return error();
}

/** The key the account's rows carry: the 9-digit root plus the 5-digit normalized branch, however old the stored tin
 * (a legacy row's tin is the 9-digit root plus a 3-digit branch). Anything but digits is stripped first. */
export function tinKeyParts(tin: unknown): [string, string] {
  const digits = String(tin).replace(/\D/g, "");
  return [digits.slice(0, 9), digits.slice(9).padStart(5, "0")];
}

/** The row for one TIN root (9 digits) and branch (5 digits), or null. Answers null when the signed-in owner is not
 * the owner the list was read for, so a chip mounted after a switch never shows even a moment of the old owner. */
export function tinRow(tinRoot: string, branch: string): TinStatusRow | null {
  // list() is read FIRST: the chip tracks it, so a row landing after this render re-runs it. An early return before
  // the read would leave the chip empty until it was mounted again.
  const rows = list()?.rows;
  if (!listIsCurrentOwners()) return null;
  if (!rows) return null;
  return rows.find((row) => row.tin_root === tinRoot && row.branch === branch) ?? null;
}

/** Set when a Fix or Verify link to the account site was opened; the next return-to-app focus reads fresh once. */
let accountSiteOpened = false;

/** The filer opened the account site (a Fix or Verify link): the next time the app becomes active the list is asked fresh. */
export function markAccountSiteOpened(): void {
  accountSiteOpened = true;
}

/** True once after the account site was opened since the last fresh read the return asked for; clears the flag. */
export function takeAccountSiteOpened(): boolean {
  const was = accountSiteOpened;
  accountSiteOpened = false;
  return was;
}

/** The signed-in owner the kept list belongs to; undefined until the first read checks. */
let owner: string | null | undefined = undefined;

/** Who the account list belongs to now (a local read, never the network): the user id, the email, null signed out. */
export function currentOwner(): string | null {
  try {
    const status = bir.cloud_account_status();
    return status.signed_in ? status.user_id || status.email || "signed-in" : null;
  } catch {
    return null;
  }
}

/** True when the kept list belongs to the owner signed in now. The owner is read once per refresh (never on a chip's
 * evaluation): between refreshes the last read's owner stands, which is what the list belongs to. */
function listIsCurrentOwners(): boolean {
  return owner !== undefined && owner !== null && currentOwnerMemo() === owner;
}

/** The owner as the last refresh read it; reading storage is a per-refresh cost, never a per-render one. */
function currentOwnerMemo(): string | null {
  return ownerNow;
}
let ownerNow: string | null = null;

/**
 * Reads the account's TINs. Screens pass 60; Queue and the moments after a change pass 0. The answer is THIS call's:
 * a thrown read answers null (never the kept list, which would pass as fresh downstream) and the kept list is marked
 * stale for the chips. A new signed-in owner clears the kept list and the refusals first: nothing of one account
 * answers for another.
 */
export async function refreshTins(maxAge: number): Promise<TinStatusList | null> {
  const ownerNowAtAsk = currentOwner();
  const changeAtAsk = changeGen;
  // Two fresh reads of the same owner's account at the same moment are one
  // server read: startup and the room-open hook can otherwise duplicate the
  // pull. A read whose owner differs (a signed-out start overtaken by a
  // sign-in, or an account switch) is never shared.
  if (inFlight && inFlight.owner === ownerNowAtAsk && inFlight.changeGen === changeAtAsk && (maxAge > 0 || inFlight.maxAge === 0)) {
    return inFlight.promise;
  }
  const gen = ++readGen;
  const run = (async (): Promise<TinStatusList | null> => {
    const me = ownerNowAtAsk;
    ownerNow = me;
    if (owner !== undefined && me !== owner) {
      list.set(null);
      refusals.set({});
    }
    owner = me;
    try {
      const answer = await bir.account_tins(maxAge);
      // The host may have changed synced profiles or details behind the screen's back, even when a newer read wins the race.
      if (answer.sync_changed) store.bump();
      // A read started later has the newer truth: an older answer landing after it must not overwrite it.
      if (gen === readGen) {
        list.set(answer);
        error.set(null);
      }
      return answer;
    } catch (e) {
      if (gen === readGen) {
        error.set(errorText(e));
        const kept = list();
        if (kept && !kept.stale) list.set({ ...kept, stale: true, rows: kept.rows.map((row) => ({ ...row, stale: true })) });
      }
      return null;
    }
  })();
  const mine = { promise: run, maxAge, owner: ownerNowAtAsk, changeGen: changeAtAsk };
  inFlight = mine;
  try {
    return await run;
  } finally {
    if (inFlight === mine) inFlight = null;
  }
}


/** The account room just opened. Startup may already have asked for this same
 * owner a moment ago; that answer is still the sign-in/launch pull, so only a
 * missing, stale or other-owner list is asked fresh here. */
export async function refreshTinsAfterAccountOpen(): Promise<TinStatusList | null> {
  const me = currentOwner();
  const kept = list();
  if (
    me !== null &&
    owner === me &&
    kept &&
    !kept.stale &&
    Math.floor(Date.now() / 1000) - kept.fetched_at < 5
  ) {
    return kept;
  }
  return refreshTins(0);
}

/** True while this TIN's Activate request runs. */
export function tinActivating(tinFull: string): boolean {
  return activating().includes(tinFull);
}

/** The refusal sentence the last Activate of this TIN ended in, or null. */
export function tinRefusal(tinFull: string): string | null {
  return refusals()[tinFull] ?? null;
}

/** Clears the refusal line (a retry, or the row showing). */
export function clearTinRefusal(tinFull: string): void {
  if (!(tinFull in refusals())) return;
  const next = { ...refusals() };
  delete next[tinFull];
  refusals.set(next);
}

/**
 * "Activate this TIN to send". The host words every refusal; this shows exactly its sentence. Whether it throws or
 * answers, the list is asked again at the server (max_age 0): an activation or a refusal saying the account already
 * holds the TIN changes what the list says.
 */
export async function activateTin(tinFull: string): Promise<TinStatusRow | null> {
  if (activating().includes(tinFull)) return null;
  activating.set([...activating(), tinFull]);
  clearTinRefusal(tinFull);
  let row: TinStatusRow | null = null;
  let thrown: string | null = null;
  try {
    row = await bir.activate_tin(tinFull);
  } catch (e) {
    thrown = errorText(e);
  }
  // Whether the activation was added or the server said it already held the
  // TIN, reads started before this point can carry the pre-change truth.
  changeGen += 1;
  await refreshTins(0);
  activating.set(activating().filter((tin) => tin !== tinFull));
  if (thrown) refusals.set({ ...refusals(), [tinFull]: thrown });
  return row;
}

/** True while this TIN's Ask-to-file request runs. */
export function tinAsking(tinFull: string): boolean {
  return asking().includes(tinFull);
}

/**
 * "Ask to file" on a row another account verified. The host words every refusal; this shows exactly its sentence.
 * Whether the ask was written or the sharing state changed under it, the list is read fresh: the row, not the press,
 * words what is true now.
 */
export async function askToFile(tinFull: string, profileId: string): Promise<void> {
  if (asking().includes(tinFull)) return;
  asking.set([...asking(), tinFull]);
  clearTinRefusal(tinFull);
  let thrown: string | null = null;
  try {
    await bir.ask_to_file(profileId);
  } catch (e) {
    thrown = errorText(e);
  }
  changeGen += 1;
  await refreshTins(0);
  asking.set(asking().filter((tin) => tin !== tinFull));
  if (thrown) refusals.set({ ...refusals(), [tinFull]: thrown });
}
