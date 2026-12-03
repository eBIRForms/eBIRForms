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
const fake = bir as unknown as Record<string, unknown>;
fake.cloud_account_server_ended_notice = () => serverEnded;
fake.cloud_account_server_ending_notice = () => 0;
fake.cloud_account_server_ending_save_done = () => null;
fake.cloud_account_gate = () => ({ unlocked: gateUnlocked, offline: false, server_url: "", email: null, detail: "" });

test("a remounted notice watch does not re-lock a valid sign-in for an earlier end", async () => {
  await boot(undefined, { firstRun: false });
  expect(app.cloudLocked()).toBe(false);
  const stop = startServerEndedNoticeWatch(20);
  try {
    await pause(100);
    expect(app.cloudLocked()).toBe(false);

    gateUnlocked = false;
    serverEnded = 2;
    await until(() => app.cloudLocked(), "the later end's lock");
  } finally {
    stop();
  }
}, 10_000);
