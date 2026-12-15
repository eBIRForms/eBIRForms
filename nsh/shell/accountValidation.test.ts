// The idle account-validation bound: focus returns validate at most once a minute; a continuously open window validates
// every five minutes, shortened to one minute while a send is Queued. The host calls are faked; Date.now is moved instead
// of waiting minutes.
import { untracked } from "nsh";
import { expect, test } from "nsh/test";
import { bir, type ReturnRow } from "../bir";
import { DEMO } from "../bir/testing";
import { app, boot, startAccountValidationWatch, startServerEndedNoticeWatch, validateCloudAccountOnFocus } from "./app";
import { store } from "./store";

const pause = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

async function until(condition: () => boolean, what: string, cap = 5_000): Promise<void> {
  const end = Date.now() + cap;
  while (!condition()) {
    if (Date.now() > end) throw new Error(`never happened in ${cap} ms: ${what}`);
    await pause(5);
  }
}

const QUEUED: ReturnRow = {
  id: 9101, tin: DEMO.tin, tin_root: "000123453", branch_code: "00000", branch_name: "Head office", taxpayer_name: "Juana Santos", branch_count: 1,
  form_code: "1601C", taxable_year: 2026, period: 10, period_label: "October 2026", status: "Queued", updated_at: "2026-11-14 09:30:00", return_key: 10, submitted_via_relay: false, confirmation_owner_only: false, send: null, account_confirmation: null,
};

let filed: ReturnRow[] = [];
let attempts = 0;
let successes = 0;
let throwNext = false;
let hold: Promise<void> | null = null;
let serverEnded = 0;
const fake = bir as unknown as Record<string, unknown>;
fake.list_returns = (which: string) => (which === "filed" ? filed : []);
fake.cloud_account_refresh = async () => {
  attempts += 1;
  if (throwNext) {
    throwNext = false;
    throw new Error("transient network error");
  }
  if (hold) await hold;
  successes += 1;
  return { server_url: "", server_url_source: "", account_url: "", signed_in: true, email: null, user_id: null, offline: false, practice: false, detail: "" };
};
fake.cloud_account_server_ended_notice = () => serverEnded;
fake.cloud_account_gate = () => ({ unlocked: serverEnded === 0, offline: false, server_url: "", email: null, detail: "" });
fake.cloud_account_server_ending_notice = () => 0;
fake.cloud_account_server_ending_save_done = () => null;

test("account validation has floors, never flushes an edit, survives errors, is single-flight, and locks on every platform", async () => {
  await boot(undefined, { firstRun: false });
  let flushes = 0;
  const unhook = app.beforeLeave(() => {
    flushes += 1;
  });
  const realNow = Date.now;
  let skew = 0;
  Date.now = () => realNow() + skew;
  const stop = startAccountValidationWatch(20);
  try {
    await until(() => attempts === 1, "the first signed-in validation");
    expect(flushes).toBe(0); // validation must not flush or blur the edit being typed (#1044 is the real fix)

    skew += 60_000;
    await pause(100);
    expect(attempts).toBe(1); // no Queued send: the five-minute idle bound does not fire at one minute

    filed = [QUEUED];
    store.bump();
    untracked(() => store.returns("filed"));
    skew += 1_000;
    await until(() => attempts === 2, "the one-minute Queued-send validation");
  } finally {
    stop();
  }

  try {
    // A focus flicker is not 20 account-server calls: inside the minute floor there is no further call.
    validateCloudAccountOnFocus();
    validateCloudAccountOnFocus();
    await pause(80);
    expect(attempts).toBe(2);

    skew += 59_000;
    validateCloudAccountOnFocus();
    await pause(80);
    expect(attempts).toBe(2);

    skew += 2_000;
    validateCloudAccountOnFocus();
    validateCloudAccountOnFocus();
    await until(() => attempts === 3, "one focus validation after the minute floor");
    await pause(80);
    expect(attempts).toBe(3);
    expect(flushes).toBe(0);

    // A transient network error is only logged: the next validation still happens and never ends the session by itself.
    throwNext = true;
    skew += 61_000;
    validateCloudAccountOnFocus();
    await until(() => attempts === 4, "the transient-error validation attempt");
    await pause(50);
    expect(successes).toBe(3);
    skew += 61_000;
    validateCloudAccountOnFocus();
    await until(() => successes === 4, "the validation after a transient error");

    // The second call inside a long first call is refused by the single-flight guard even after the focus floor.
    let release!: () => void;
    hold = new Promise<void>((done) => {
      release = done;
    });
    skew += 61_000;
    validateCloudAccountOnFocus();
    await until(() => attempts === 6, "the single-flight validation start");
    skew += 61_000;
    validateCloudAccountOnFocus();
    await pause(80);
    expect(attempts).toBe(6);
    release();
    await until(() => successes === 5, "the single-flight validation finish");
    hold = null;

    // A backward wall-clock step must not mute validation until the clock catches up: negative elapsed wall time is
    // unreliable, so the next focus return validates instead of waiting forever.
    skew -= 120_000;
    validateCloudAccountOnFocus();
    await until(() => attempts === 7, "the validation after a backward clock step");
    await until(() => successes === 6, "the backward-clock validation finish");

    // A host call that never answers must not wedge the single-flight flag: after its bound, a later validation runs.
    hold = new Promise<void>(() => {});
    skew += 61_000;
    validateCloudAccountOnFocus();
    await until(() => attempts === 8, "the hung validation start");
    hold = null;
    const hungDeadline = realNow() + 12_000;
    while (attempts === 8 && realNow() < hungDeadline) {
      await pause(100);
      skew += 61_000;
      validateCloudAccountOnFocus();
    }
    expect(attempts).toBe(9);
    await until(() => successes === 7, "the validation after the hung call timed out");

    // No call while a lock or the signed-out gate is in front.
    app.setCloudLocked(true);
    const lockedAttempts = attempts;
    skew += 61_000;
    validateCloudAccountOnFocus();
    await pause(80);
    expect(attempts).toBe(lockedAttempts);
    app.setCloudLocked(false);

    // The shared shell consumes the server-ended generation: desktop-only polling is not what brings the gate up.
    const stopNotice = startServerEndedNoticeWatch(20);
    serverEnded = 1;
    await until(() => app.cloudLocked(), "the shared shell's server-ended notice lock");
    stopNotice();

    const signedOutAttempts = attempts;
    skew += 61_000;
    validateCloudAccountOnFocus();
    await pause(80);
    expect(attempts).toBe(signedOutAttempts);
  } finally {
    unhook();
    Date.now = realNow;
  }
}, 30_000);
