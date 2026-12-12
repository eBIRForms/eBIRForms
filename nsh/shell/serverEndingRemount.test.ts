// Regression for #1057: a notice generation from an end that preceded this valid sign-in must not lock the shell again
// when the shared shell's watch is mounted again. A later end, whose host gate really is locked, still locks.
import { expect, test } from "nsh/test";
import { bir } from "../bir";
import { app, boot, startServerEndedNoticeWatch } from "./app";

const pause = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

async function until(condition: () => boolean, what: string, cap = 3_000): Promise<void> {
  const end = Date.now() + cap;
  while (!condition()) {
    if (Date.now() > end) throw new Error(`never happened in ${cap} ms: ${what}`);
    await pause(5);
  }
}

let serverEnded = 1;
let gateUnlocked = true;
let gateReads = 0;
const fake = bir as unknown as Record<string, unknown>;
fake.cloud_account_server_ended_notice = () => serverEnded;
fake.cloud_account_server_ending_notice = () => 0;
fake.cloud_account_server_ending_save_done = () => null;
fake.cloud_account_gate = () => {
  gateReads += 1;
  return { unlocked: gateUnlocked, offline: false, server_url: "", email: null, detail: "" };
};

test("a remounted notice watch does not re-lock a valid sign-in for an earlier end", async () => {
  await boot(undefined, { firstRun: false });
  expect(app.cloudLocked()).toBe(false);
  // The gate is read exactly when a watch first meets an end; boot may have read it before this watch existed.
  gateReads = 0;
  const stop = startServerEndedNoticeWatch(20);
  try {
    // Waiting for that read proves the poll that saw the earlier end ran its whole comparison, on a loaded machine
    // too, before the valid sign-in is checked.
    await until(() => gateReads > 0, "the first end's gate read", 10_000);
    expect(app.cloudLocked()).toBe(false);

    gateUnlocked = false;
    serverEnded = 2;
    await until(() => app.cloudLocked(), "the later end's lock", 10_000);
  } finally {
    stop();
  }
}, 20_000);
