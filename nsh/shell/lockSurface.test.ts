import { expect, test } from "nsh/test";
import { bir, WRAPPED } from "../bir/functions";
import { createDemoTaxpayer, DEMO } from "../bir/testing";

// Verbs that must still answer behind the lock because they ARE the lock, sign-in, migration, or computer state.
// Every newly wrapped verb is a room verb until this set deliberately says otherwise, so adding one fails below.
const DATALESS = new Set([
  "agent_take",
  "forms_catalog",
  "list_rdos",
  "list_zip_codes",
  "screen_forms_index",
  "tax_year_bounds",
  "auth_state",
  "cloud_account_email_cancel",
  "cloud_account_email_pending",
  "cloud_account_email_resend",
  "cloud_account_email_start",
  "cloud_account_email_verify",
  "cloud_account_gate",
  "cloud_account_refresh",
  "cloud_account_session_closed",
  "cloud_account_session_opened",
  "cloud_account_sign_out",
  "cloud_account_status",
  "dismiss_update",
  "install_update",
  "legacy_unlock_not_mine",
  "legacy_unlock_state",
  "legacy_unlock_try",
  "lock_now",
  "mac_login",
  "migration_offer_answer",
  "migration_state",
  "migration_try_again",
  "owner_lock_state",
  "returns_waiting_count",
  "safety_copy_status",
  "set_owner_pin",
  "shell_set_chrome",
  "system_info",
  "taxpayer_auth",
  "update_status",
  "use_recovery_key",
  "verify_admin_pin",
  "verify_admin_totp",
  "verify_owner_pin",
  "verify_owner_totp",
  "verify_taxpayer_pin",
  "verify_taxpayer_totp",
]);

async function answered(name: string): Promise<boolean> {
  try {
    const value = (bir as unknown as Record<string, (...args: unknown[]) => unknown>)[name]();
    if (value instanceof Promise) {
      let slow = false;
      const answer = await Promise.race([
        value.then(
          () => "answered",
          () => "refused",
        ),
        new Promise<"slow">((done) => setTimeout(() => {
          slow = true;
          done("slow");
        }, 300)),
      ]);
      if (answer === "slow") return true;
      return answer === "answered";
    }
    return true;
  } catch {
    return false;
  }
}

test("every exported room verb refuses while the room is locked", async () => {
  createDemoTaxpayer();
  bir.setup_solo(DEMO.tinRoot.replaceAll("-", ""));
  bir.set_taxpayer_pin(DEMO.tinRoot.replaceAll("-", ""), "1234");
  expect(bir.lock_now()).toBe(true);

  const opened: string[] = [];
  for (const { name } of WRAPPED) {
    if (!DATALESS.has(name) && (await answered(name))) opened.push(name);
  }
  expect(opened).toEqual([]);
}, 60_000);
