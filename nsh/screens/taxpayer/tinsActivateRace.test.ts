// Round-3 activation races: the fresh read after Activate must not join a read that started before the account changed.
import { expect, test } from "nsh/test";
import { bir } from "../../bir";
import { activateTin, refreshTins, tinsList } from "./tins";

function row(root: string, state: string) {
  return {
    tin_root: root,
    branch: "00000",
    state,
    status: state === "activated" ? "approved" : null,
    message: null,
    action_url: null,
    test_only: false,
    stale: false,
    fetched_at: Math.floor(Date.now() / 1000),
  };
}

function answer(state: string) {
  return { rows: [row("111111111", state)], complete: true, stale: false, fetched_at: Math.floor(Date.now() / 1000), sync_changed: false, sync_error: null };
}

test("refresh after activate starts a post-change read instead of joining a pre-change read", async () => {
  const table = bir as unknown as Record<string, unknown>;
  table.cloud_account_status = () => ({
    server_url: "http://localhost:3008",
    server_url_source: "build",
    account_url: "",
    signed_in: true,
    email: "owner@example.com",
    user_id: "owner",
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
      return answer("not_activated");
    }
    return answer("activated");
  };
  table.activate_tin = async (_tin: string) => row("111111111", "activated");

  const early = refreshTins(0);
  await new Promise((resolve) => setTimeout(resolve, 30));
  expect(reads).toBe(1);

  const activation = activateTin("11111111100000");
  for (let i = 0; i < 30 && reads < 2; i++) await new Promise((resolve) => setTimeout(resolve, 10));
  expect(reads).toBe(2);
  releaseFirst!();
  await activation;
  await early;

  expect(tinsList()?.rows[0]?.state).toBe("activated");
});
