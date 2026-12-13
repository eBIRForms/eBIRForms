// Round-2 account read races: an in-flight read is shared only for the same owner, and a sync write bumps the store even when that answer loses the race.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { store } from "../../shell/store";
import { refreshTins } from "./tins";

function row(root: string) {
  return {
    tin_root: root,
    branch: "00000",
    state: "activated",
    status: "approved",
    message: null,
    action_url: null,
    test_only: false,
    stale: false,
    fetched_at: Math.floor(Date.now() / 1000),
  };
}

test("an owner switch does not share an in-flight read, and the losing sync answer still bumps the store", async () => {
  const table = bir as unknown as Record<string, unknown>;
  let owner = "owner-a";
  table.cloud_account_status = () => ({
    server_url: "http://localhost:3008",
    server_url_source: "build",
    account_url: "",
    signed_in: true,
    email: `${owner}@example.com`,
    user_id: owner,
    offline: false,
    practice: false,
    detail: "",
  });

  let probeReads = 0;
  expect(store.read("a1-sync-probe", () => ++probeReads, 0)).toBe(1);

  let reads = 0;
  let releaseFirst: (() => void) | null = null;
  const firstGate = new Promise<void>((resolve) => {
    releaseFirst = resolve;
  });
  table.account_tins = async (_maxAge: number) => {
    reads += 1;
    if (reads === 1) {
      await firstGate;
      return { rows: [row("111111111")], complete: true, stale: false, fetched_at: Math.floor(Date.now() / 1000), sync_changed: true, sync_error: null };
    }
    return { rows: [row("222222222")], complete: true, stale: false, fetched_at: Math.floor(Date.now() / 1000), sync_changed: false, sync_error: null };
  };

  const first = refreshTins(0);
  await new Promise((resolve) => setTimeout(resolve, 30));
  expect(reads).toBe(1);
  owner = "owner-b";

  const second = await refreshTins(60);
  expect(reads).toBe(2);
  expect(second?.rows[0]?.tin_root).toBe("222222222");

  releaseFirst!();
  const firstAnswer = await first;
  expect(firstAnswer?.rows[0]?.tin_root).toBe("111111111");

  expect(store.read("a1-sync-probe", () => ++probeReads, 0)).toBe(2);
  expect(probeReads).toBe(2);
});
