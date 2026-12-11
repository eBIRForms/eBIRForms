// Round-3 account read joining: a caller that joins a read receives that read's own answer, not whichever list is newest when it lands.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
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

function answer(root: string) {
  return { rows: [row(root)], complete: true, stale: false, fetched_at: Math.floor(Date.now() / 1000), sync_changed: false, sync_error: null };
}

test("a joiner receives the joined read's own answer, not a newer owner's list", async () => {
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

  let reads = 0;
  let releaseFirst: (() => void) | null = null;
  const firstGate = new Promise<void>((resolve) => {
    releaseFirst = resolve;
  });
  table.account_tins = async (_maxAge: number) => {
    reads += 1;
    if (reads === 1) {
      await firstGate;
      return answer("111111111");
    }
    return answer("222222222");
  };

  const first = refreshTins(0);
  await new Promise((resolve) => setTimeout(resolve, 30));
  const joined = refreshTins(60);
  expect(reads).toBe(1);

  owner = "owner-b";
  const newer = await refreshTins(0);
  expect(newer?.rows[0]?.tin_root).toBe("222222222");
  releaseFirst!();

  expect((await joined)?.rows[0]?.tin_root).toBe("111111111");
  expect((await first)?.rows[0]?.tin_root).toBe("111111111");
});
