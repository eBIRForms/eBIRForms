// The idle account-validation bound: a focus return validates at once; a continuously open window validates every
// five minutes, shortened to one minute while a send is Queued. The host call is faked; Date.now is moved instead of
// waiting minutes.
import { untracked } from "nsh";
import { expect, test } from "nsh/test";
import { bir, type ReturnRow } from "../bir";
import { DEMO } from "../bir/testing";
import { boot, startAccountValidationWatch, validateCloudAccountOnFocus } from "./app";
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
  form_code: "1601C", taxable_year: 2026, period: 10, period_label: "October 2026", status: "Queued", updated_at: "2026-11-14 09:30:00", return_key: 10, submitted_via_relay: false, send: null,
};

let filed: ReturnRow[] = [];
let validations = 0;
const fake = bir as unknown as Record<string, unknown>;
fake.list_returns = (which: string) => (which === "filed" ? filed : []);
fake.cloud_account_refresh = async () => {
  validations += 1;
  return { server_url: "", server_url_source: "", account_url: "", signed_in: true, email: null, user_id: null, offline: false, practice: false, detail: "" };
};

test("idle validation is five minutes, one minute while a send is queued, and immediate on focus", async () => {
  await boot(undefined, { firstRun: false });
  const realNow = Date.now;
  let skew = 0;
  Date.now = () => realNow() + skew;
  const stop = startAccountValidationWatch(20);
  try {
    await until(() => validations === 1, "the first signed-in validation");

    skew += 60_000;
    await pause(100);
    expect(validations).toBe(1); // no Queued send: the five-minute idle bound does not fire at one minute

    filed = [QUEUED];
    store.bump();
    untracked(() => store.returns("filed"));
    skew += 1_000;
    await until(() => validations === 2, "the one-minute Queued-send validation");

    validateCloudAccountOnFocus();
    await until(() => validations === 3, "the focus-return validation");
  } finally {
    stop();
    Date.now = realNow;
  }
});
