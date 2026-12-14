// Regression for #1044 box 3: the Queued key is account data. Even a manual queued-poll step reads nothing while the
// owner PIN page is in front of the frame.
import { expect, test } from "nsh/test";
import { bir, type ReturnRow } from "../bir";
import { createDemoTaxpayer, DEMO } from "../bir/testing";
import { app, boot, pollSteps } from "./app";
import { store } from "./store";

const ROW: ReturnRow = {
  id: 9101, tin: DEMO.tin, tin_root: "000123453", branch_code: "00000", branch_name: "Head office", taxpayer_name: "Juana Santos", branch_count: 1,
  form_code: "1601C", taxable_year: 2026, period: 10, period_label: "October 2026", status: "Queued", updated_at: "2026-11-14 09:30:00", return_key: 10, submitted_via_relay: false, confirmation_owner_only: false, send: null, account_confirmation: null,
};

let reads = 0;
const fake = bir as unknown as Record<string, unknown>;
fake.list_returns = (which: string) => {
  if (which !== "filed") return [];
  reads += 1;
  return [ROW];
};
let ownerUnlocked = true;
fake.lock_now = () => {
  ownerUnlocked = false;
  return true;
};
fake.owner_lock_state = () => ({ room_open: true, store_lost: false, has_pin: true, has_credential: true, needs_totp: false, totp_proven: false, reset_proven: false, first_pin_proof_required: false, first_pin_proof_proven: false, recovery_key: false, device_proof: false, biometrics_on: false, set_at: "2026-01-01T00:00:00Z", unlocked: ownerUnlocked, failures: 0, wait_secs: 0 });

test("a queued-poll step reads nothing behind the owner PIN lock", async () => {
  createDemoTaxpayer();
  await boot(undefined, { firstRun: false });
  expect(app.chromeVisible()).toBe(true);
  expect(app.lockOwnerNow()).toBe(true);
  expect([app.ownerGate(), app.chromeVisible()]).toEqual(["locked", false]);

  store.forget("returns:filed");
  const before = reads;
  pollSteps.queued();
  expect(reads).toBe(before);
}, 10_000);
