// Helpers for tests that reach the door. Tests only: a screen never imports this file.
import { host } from "nsh";
import { Door } from "ebirforms/native";
import { create_taxpayer, list_taxpayers, screen_forms_index } from "./functions";
import type { Taxpayer } from "./functions";

// A test entry may name its database with `open(entry, { host: { params: { database } } })`. This module is
// imported before the shell modules that boot the door, so the name lands before the first database open.
const requestedDatabase = (host.params as { database?: string } | null)?.database;
if (requestedDatabase) Door.useDatabase(requestedDatabase);

/** The demo taxpayer of the repo (the only one tests and screenshots may name): Juana Santos, TIN 000-123-453-00000. */
export const DEMO = {
  name: "Juana Santos",
  /** The TIN root, with dashes as the screens type it. */
  tinRoot: "000-123-453",
  /** The head office TIN as the host functions take it (screen_form_open, queue_form_draft, ...). */
  tin: "00012345300000",
  /** The head office TIN as shown. */
  tinDisplay: "000-123-453-00000",
} as const;

/**
 * Names the database file this engine thread opens, before anything else calls the door. Test environments
 * only (`EBIR_TEST_ENV=1`, which every recipe sets). Without it a test environment opens a fresh scratch
 * database in the temp folder, so most tests need nothing. A path inside the owner's data is refused.
 */
export function useDatabase(path: string): string {
  return Door.useDatabase(path);
}

/** Writes one recovery notice beside a test database, so shell tests must read the durable file. */
export function writeRecoveryNotice(database: string, copy: string, unreadable = false): void {
  Door.writeRecoveryNotice(database, copy, unreadable);
}

/**
 * Boots the door and builds the form schemas (the host builds all 43 on its first form call: one process-wide once, 1 to 2 s in a
 * debug build and several on a slow runner). A headless run cuts every JS call off at 2 s, a bundle's load has 10 s: call this at the
 * top level of a test file or a fixture (never inside a test or a component), so the first test does not start cold.
 */
export function warmForms(): void {
  list_taxpayers();
  screen_forms_index();
}

/** Creates the demo taxpayer (Juana Santos, an individual with a head office in Quezon City) unless it exists. */
export function createDemoTaxpayer(): Taxpayer {
  const existing = list_taxpayers().find((taxpayer) => taxpayer.tin_root === DEMO.tinRoot.replaceAll("-", ""));
  if (existing) return existing;
  return create_taxpayer({
    tin_root: DEMO.tinRoot,
    name: DEMO.name,
    taxpayer_type: "Individual",
    head_office: {
      rdo_code: "039",
      registered_address: "Quezon City",
      zip_code: "1100",
      phone: "09170000000",
      email: "juana@example.com",
    },
  });
}

/** The canned TIN-list variants of the tins fixtures (D2 tests). */
export type FakeTinsKind = "activated" | "pending" | "fix" | "unverified" | "paused" | "rejected" | "not_activated" | "activated_cannot_send" | "test" | "stale" | "multi" | "incomplete" | "error" | "share_can_ask" | "share_asked" | "share_declined" | "share_view" | "share_full" | "share_held" | "share_held_ready" | "share_ended";

/** The refusal fake activate_tin throws (the host's own sentences), or "ok" for the added row. */
export type FakeActivateKind = "ok" | "bad_tin" | "name_missing" | "name_too_long" | "bad_request" | "forbidden" | "test_tin" | "tin_already_active" | "tin_already_added" | "claim_already_pending" | "too_many_unverified" | "rate_limited" | "other";

/** Every refusal sentence the host words, keyed by the fixture's name for it. */
export const FAKE_REFUSALS: Record<Exclude<FakeActivateKind, "ok">, string> = {
  bad_tin: "This TIN is not valid.",
  name_missing: "Add the registered name first.",
  name_too_long: "This name is too long. Shorten it and try again.",
  bad_request: "Buwiz could not read this request. Update Buwiz Forms and try again.",
  forbidden: "This sign-in cannot add TINs. Sign out of Buwiz and sign in again.",
  test_tin: "Test TINs are added by Buwiz.",
  tin_already_active: "This TIN is already activated on your account.",
  tin_already_added: "This TIN is already on your account, waiting to be verified.",
  claim_already_pending: "Buwiz is checking this TIN.",
  too_many_unverified: "Your account has 20 TINs waiting to be verified. Verify or remove one on your account first.",
  rate_limited: "Too many tries. Try again in 12 minutes.",
  other: "The Buwiz server could not add this TIN (fizzy).",
};

/**
 * Fakes the account's TIN list and the Activate and queue verbs on the bir module object of a fixture (D2). The demo
 * TIN's head office is the row; "multi" adds the peer's. Every call is read out (`account_tins(0)`, `activate_tin(...)`,
 * `queue_form_draft(...)`, `screen_form_queue(...)`) so a test proves what the host was asked, and with which max_age.
 */
export function installFakeTins(
  bir: Record<string, unknown>,
  kind: FakeTinsKind,
  activateKind: FakeActivateKind | undefined,
  readout: (line: string) => void,
  opts: { errorAfter?: number; ownerFlipAfter?: number; ownerFlipAtRead?: number; errorAtRead?: number; refusalText?: string; askError?: string; delayMs?: number; neverAnswer?: boolean; flipToAfterActivate?: FakeTinsKind } = {},
): { setKind: (kind: FakeTinsKind) => void } {
  const now = Math.floor(Date.now() / 1000);
  const root = DEMO.tinRoot.replaceAll("-", "");
  const base = {
    profile_id: null as string | null,
    tin_root: root,
    branch: "00000",
    action_url: null as string | null,
    server_status: null as string | null,
    test_only: false,
    can_send: false,
    owned_elsewhere: false,
    shared: null as { role: string; since: number | null } | null,
    access_request: null as { state: string; asked_at: number | null; answered_at: number | null } | null,
    share: "none" as "none" | "can_ask" | "asked" | "declined" | "view" | "full" | "held" | "ended",
    ask_again_at: null as number | null,
    share_note: null as string | null,
    stale: false,
    fetched_at: now,
  };
  const serverRow = { profile_id: "profile-fixture", server_status: "unverified" };
  let flipped = false;
  let currentKind = kind;
  const shareRows = (k: FakeTinsKind) => {
    const unverified = {
      ...base,
      ...serverRow,
      owned_elsewhere: true,
      server_status: "unverified",
      state: "fix",
      message: "Not verified. Verify it with its papers to send returns.",
      action_url: "https://account.buwiz.example.test/tins/verify/1",
    };
    if (k === "share_can_ask") return [{ ...unverified, share: "can_ask" }];
    if (k === "share_asked") return [{ ...unverified, share: "asked", access_request: { state: "open", asked_at: now - 86400, answered_at: null } }];
    if (k === "share_declined") return [{ ...unverified, share: "declined", access_request: { state: "declined", asked_at: now - 2 * 86400, answered_at: now - 86400 }, ask_again_at: now + 6 * 86400 }];
    if (k === "share_view") return [{
      ...unverified,
      share: "view",
      access_request: { state: "view", asked_at: now - 2 * 86400, answered_at: now - 86400 },
      shared: { role: "view", since: now - 86400 },
      share_note: "You can view this TIN, but the owner did not allow filing for it.",
    }];
    if (k === "share_full") return [{
      ...unverified,
      server_status: "approved",
      state: "activated",
      message: null,
      can_send: true,
      share: "full",
      access_request: { state: "file", asked_at: now - 2 * 86400, answered_at: now - 86400 },
      shared: { role: "file", since: now - 86400 },
    }];
    if (k === "share_held") return [{
      ...unverified,
      share: "held",
      access_request: { state: "file", asked_at: now - 2 * 86400, answered_at: now - 86400 },
      shared: { role: "file", since: now - 86400 },
      share_note: "Sending for this TIN is not available right now. Try again later.",
    }];
    if (k === "share_held_ready") return [{
      ...unverified,
      server_status: "approved",
      state: "activated",
      message: null,
      action_url: null,
      share: "held",
      access_request: { state: "file", asked_at: now - 2 * 86400, answered_at: now - 86400 },
      shared: { role: "file", since: now - 86400 },
      share_note: "Sending for this TIN is not available right now. Try again later.",
    }];
    if (k === "share_ended") return [{
      ...unverified,
      share: "ended",
      access_request: { state: "file", asked_at: now - 2 * 86400, answered_at: now - 86400 },
      share_note: "Sharing of this TIN with your account has ended.",
    }];
    return null;
  };
  const rows = () => {
    const flipKind = opts.flipToAfterActivate ?? (kind === "share_can_ask" || kind === "share_ended" ? "share_asked" : undefined);
    const k = flipped && flipKind ? flipKind : currentKind;
    const sharing = shareRows(k);
    if (sharing) return sharing;
    if (k === "activated") return [{ ...base, ...serverRow, server_status: "approved", state: "activated", message: null, can_send: true }];
    if (k === "activated_cannot_send") return [{ ...base, ...serverRow, server_status: "approved", state: "activated", message: null, can_send: false }];
    if (k === "pending") return [{ ...base, ...serverRow, server_status: "pending", state: "pending", message: "Buwiz is verifying this TIN. It usually takes a day." }];
    if (k === "fix") return [{ ...base, ...serverRow, server_status: "needs_fix", state: "fix", message: "The registered name does not match. Check it on your account.", action_url: "https://account.buwiz.example.test/tins/fix/1" }];
    if (k === "unverified") return [{ ...base, ...serverRow, server_status: "unverified", state: "fix", message: "Not verified. Verify it with its papers to send returns.", action_url: "https://account.buwiz.example.test/tins/verify/1" }];
    if (k === "paused") return [{ ...base, ...serverRow, server_status: "paused", state: "pending", message: "Sending is paused for this TIN." }];
    if (k === "rejected") return [{ ...base, ...serverRow, server_status: "rejected", state: "fix", message: "Buwiz could not verify this TIN." }];
    if (k === "not_activated") return [{ ...base, state: "not_activated", message: null }];
    if (k === "test") return [{ ...base, ...serverRow, server_status: "approved", state: "activated", message: null, test_only: true, can_send: true }];
    if (k === "multi") return [
      { ...base, ...serverRow, server_status: "approved", state: "activated", message: null, can_send: true },
      { ...base, ...serverRow, tin_root: "000111233", branch: "00000", server_status: "pending", state: "pending", message: "Buwiz is verifying this TIN." },
    ];
    if (k === "stale") return [{ ...base, ...serverRow, server_status: "approved", state: "activated", message: null, stale: true, fetched_at: now - 86400 * 3, can_send: true }];
    return [];
  };
  // The sign-in the list belongs to: owner A, or owner B once ownerFlipAfter reads are behind (the account-switch test).
  // Both are signed in: the chips only make sense signed in, and the switch is what must clear the kept list.
  let reads = 0;
  const ownerId = () => {
    if (opts.ownerFlipAtRead !== undefined) return reads + 1 >= opts.ownerFlipAtRead ? "owner-b" : "owner-a";
    return opts.ownerFlipAfter !== undefined && reads > opts.ownerFlipAfter ? "owner-b" : "owner-a";
  };
  bir.cloud_account_status = () => ({
    server_url: "http://localhost:3008",
    server_url_source: "build",
    account_url: "",
    signed_in: true,
    email: `${ownerId()}@example.com`,
    user_id: ownerId(),
    offline: false,
    practice: false,
    detail: "",
  });
  bir.account_tins = async (maxAge: number) => {
    readout(`account_tins(${maxAge})`);
    if (opts.neverAnswer) await new Promise(() => {});
    if (opts.delayMs) await new Promise((resolve) => setTimeout(resolve, opts.delayMs));
    reads += 1;
    const k = flipped && opts.flipToAfterActivate ? opts.flipToAfterActivate : currentKind;
    if (
      (!flipped && currentKind === "error") ||
      (opts.errorAfter !== undefined && reads > opts.errorAfter) ||
      (opts.errorAtRead !== undefined && reads >= opts.errorAtRead)
    ) throw new Error("Sign in to Buwiz to see your TINs.");
    // An incomplete list still carries the rows it has: completeness is its own fact, and the gate must read it.
    if (k === "incomplete") return { rows: [{ ...base, state: "not_activated", message: null }], complete: false, stale: false, fetched_at: now, sync_changed: false, sync_error: null };
    return { rows: rows(), complete: true, stale: k === "stale", fetched_at: now, sync_changed: false, sync_error: null };
  };
  bir.verification_profile = async (profileId: string) => {
    const row = rows()[0] ?? { ...base, state: "not_activated", message: null };
    const message = row.message;
    return {
      profile_id: profileId,
      tin_root: row.tin_root,
      branch: row.branch,
      state: row.state,
      status: row.server_status ?? "unverified",
      message,
      required: ["tin_id", "selfie"],
      required_if_company: [],
      documents: [],
      fix_reasons: row.server_status === "needs_fix" && message ? [{ code: "registered_name", label: "Registered name", message }] : [],
      fix_note: null,
    };
  };
  bir.activate_tin = async (tinFull: string) => {
    readout(`activate_tin(${tinFull})`);
    if (opts.flipToAfterActivate) flipped = true;
    if (opts.refusalText) throw new Error(opts.refusalText);
    if (activateKind && activateKind !== "ok") throw new Error(FAKE_REFUSALS[activateKind]);
    return { ...base, ...serverRow, server_status: "pending", tin_root: tinFull.slice(0, 9), branch: tinFull.slice(9), state: "pending", message: "Buwiz is verifying this TIN." };
  };
  bir.ask_to_file = async (profileId: string) => {
    readout(`ask_to_file(${profileId})`);
    if (opts.askError) throw new Error(opts.askError);
    flipped = true;
    return { state_changed: false, request: { id: "ask-fixture", tax_profile_id: profileId, state: "open", asked_at: now, answered_at: null } };
  };
  bir.queue_form_draft = (...args: unknown[]) => {
    readout(`queue_form_draft(${String(args[0])})`);
    return null;
  };
  bir.screen_form_queue = (...args: unknown[]) => {
    readout(`screen_form_queue(${String(args[0])})`);
    return null;
  };
  return {
    setKind(next: FakeTinsKind) {
      currentKind = next;
      flipped = false;
    },
  };
}
