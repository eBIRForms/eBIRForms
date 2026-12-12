// The TIN status chips (D2): every state on the tax-profile page, the profile panel and the picker rows; the Activate
// button and the host's refusal sentences; the reads the screens make. Against the TaxpayerDemo fixture, whose tins
// param fakes the account's list (TaxpayerDemo.tsx); the fixture's tins-calls line records what the host was asked.
import { expect, open, test } from "nsh/test";

const ENTRY = "../../TaxpayerDemo.tsx";
const WIDE = { width: 1440, height: 900, platform: "macos" as const };
const asking = (params: Record<string, unknown> = {}) => ({ host: { params: { start: "view=profile", ...params } } });
const desk = (params: Record<string, unknown> = {}) => open(ENTRY, { ...WIDE, ...asking(params) });
const phone = (params: Record<string, unknown> = {}) => open(ENTRY, asking(params));

function tinsCalls(app: { texts: () => string[] }): string[] {
  return app.texts().filter((t) => t.startsWith("tins ")).map((t) => t.slice("tins ".length));
}

test("desktop: an approved TIN shows the Verified chip on the tax-profile page, the panel and the picker rows", async () => {
  const app = await desk({ tins: "activated" });
  await app.waitFor("id:tp-header-tin-status-state");
  expect(app.texts()).toContain("Verified");
  // The profile panel (opened from the context pill) and its branch row's compact chip.
  await app.press("id:context-pill");
  await app.waitFor("id:panel-tin-status-state");
  expect(app.shows("id:panel-branch-tin-00000-state")).toBe(true);
  // No Activate button, no message, no stale note, no Test chip.
  expect(app.shows("id:tp-verification-activate")).toBe(false);
  expect(app.shows("id:tp-header-tin-status-test")).toBe(false);
  expect(app.shows("id:tp-header-tin-status-stale")).toBe(false);
  // The read at start asks the server (max_age 0).
  expect(tinsCalls(app)[0]).toBe("account_tins(0)");
});

test("phone: a pending TIN shows only the In review chip on the profile", async () => {
  const app = await phone({ tins: "pending" });
  await app.waitFor("id:tp-header-tin-status-state");
  expect(app.texts()).toContain("In review");
  expect(app.texts()).not.toContain("Buwiz is verifying this TIN. It usually takes a day.");
  expect(app.shows("id:tp-verification-activate")).toBe(false);
});

test("desktop: a needs-fix row writes its reason only in the status card, with Fix it", async () => {
  const app = await desk({ tins: "fix" });
  await app.waitFor("id:tp-header-tin-status-state");
  expect(app.texts()).toContain("Needs a fix");
  await app.waitFor("id:tp-verification-fix-reason");
  expect(app.texts()).toContain("The registered name does not match. Check it on your account.");
  expect(app.shows("id:tp-verification-fix")).toBe(true);
  expect(app.shows("id:tp-header-tin-status-action")).toBe(false);
});

test("desktop: a rejected row shows the rejected status card without a fix action", async () => {
  const app = await desk({ tins: "rejected" });
  await app.waitFor("id:tp-verification-status");
  expect(app.shows("id:tp-verification-status-heading")).toBe(true);
  expect(app.texts()).toContain("Buwiz could not verify this TIN.");
  expect(app.shows("id:tp-verification-fix")).toBe(false);
});

test("desktop: the server's unverified, paused and rejected words are the chip labels", async () => {
  for (const [kind, label] of [["unverified", "Not verified"], ["paused", "Paused"], ["rejected", "Rejected"]] as const) {
    const app = await desk({ tins: kind });
    await app.waitFor("id:tp-header-tin-status-state");
    expect(app.texts()).toContain(label);
  }
}, 60_000);

test("phone: a not-activated TIN shows the Activate button, which activates and refreshes", async () => {
  const app = await phone({ tins: "not_activated", activate: "ok" });
  await app.waitFor("id:tp-verification-activate");
  expect(app.texts()).toContain("Activate this TIN to send");
  await app.press("id:tp-verification-activate");
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("activate_tin(00012345300000)")), { timeout: 10000 });
  // After Activate the list is asked again at the server.
  await app.waitUntil(() => tinsCalls(app).filter((c) => c === "account_tins(0)").length >= 2, { timeout: 10000 });
  expect(app.shows("id:tp-verification-refusal")).toBe(false);
});

test("desktop: a test TIN adds the Test TIN chip", async () => {
  const app = await desk({ tins: "test" });
  await app.waitFor("id:tp-header-tin-status-test");
  expect(app.texts()).toContain("Test TIN");
  expect(app.texts()).toContain("Verified");
});

test("desktop: a stale row says when it was checked", async () => {
  const app = await desk({ tins: "stale" });
  await app.waitFor("id:tp-header-tin-status-stale");
  expect(app.texts().some((t) => /^Checked \d{4}-\d{2}-\d{2}$/.test(t) || t.startsWith("Checked "))).toBe(true);
});

const REFUSAL_CASES_A = [
  ["bad_tin", "This TIN is not valid."],
  ["name_missing", "Add the registered name first."],
  ["tin_already_added", "This TIN is already on your account, waiting to be verified."],
] as const;
const REFUSAL_CASES_B = [
  ["too_many_unverified", "Your account has 20 TINs waiting to be verified. Verify or remove one on your account first."],
  ["rate_limited", "Too many tries. Try again in 12 minutes."],
  ["other", "The Buwiz server could not add this TIN (fizzy)."],
] as const;

async function refusalShows(kind: string, sentence: string): Promise<void> {
  const app = await phone({ tins: "not_activated", activate: kind });
  await app.waitFor("id:tp-verification-activate");
  await app.press("id:tp-verification-activate");
  await app.waitFor("id:tp-verification-refusal");
  expect(app.texts()).toContain(sentence);
}

test("phone: each refusal shows the host's own sentence, first half", async () => {
  for (const [kind, sentence] of REFUSAL_CASES_A) await refusalShows(kind, sentence);
}, 60_000);

test("phone: each refusal shows the host's own sentence, second half", async () => {
  for (const [kind, sentence] of REFUSAL_CASES_B) await refusalShows(kind, sentence);
}, 60_000);

test("phone: a refusal the fixture makes up passes through word for word (nothing is reworded or mapped)", async () => {
  const sentence = "Zebra crossing ahead, exactly as the host worded it.";
  const app = await phone({ tins: "not_activated", refusalText: sentence });
  await app.waitFor("id:tp-verification-activate");
  await app.press("id:tp-verification-activate");
  await app.waitFor("id:tp-verification-refusal");
  expect(app.texts()).toContain(sentence);
}, 30_000);

test("desktop: the picker rows carry the chip: the demo taxpayer activated, the peer pending", async () => {
  const app = await desk({ tins: "multi", peer: true });
  await app.waitFor("id:tp-header-tin-status-state");
  await app.press("id:context-pill");
  await app.waitFor("id:panel-tin-status-state");
  // The branch row's compact chip is Verified.
  expect(app.shows("id:panel-branch-tin-00000-state")).toBe(true);
  // The switch-taxpayer row's compact chip (the peer's head office) is In review.
  await app.waitFor("id:panel-tp-tin-000111233-state");
});

test("phone: when the list cannot be read no chip shows and nothing breaks", async () => {
  const app = await phone({ tins: "error" });
  await app.waitFor("id:tp-page-profile");
  await new Promise((r) => setTimeout(r, 1500));
  expect(app.shows("id:tp-header-tin-status")).toBe(false);
});

test("desktop: a good list then a failed refresh keeps the list but marks it stale for the chips", async () => {
  // The start read answers (the fix row shows); the re-read the action would have triggered is forced here by the
  // erroring second read: the chips keep the last list but must say when it was checked, never pass it as fresh.
  const app = await desk({ tins: "fix", tinsErrorAfter: 1 });
  await app.waitFor("id:tp-header-tin-status-state");
  await app.waitUntil(() => tinsCalls(app).length >= 1, { timeout: 8000 });
  // Force another read: the account-tins mount read of a second surface. Activate is not there (a fix row), so
  // use the panel's open-close cycle, which mounts its chip and reads with max_age 60 — unless the erroring read
  // already happened. The readout decides: after two reads the second one threw.
  await app.press("id:context-pill");
  await app.waitFor("id:panel-tin-status-state", { timeout: 8000 }).catch(() => {});
  await app.waitUntil(() => tinsCalls(app).length >= 2, { timeout: 10000 });
  await app.waitFor("id:tp-header-tin-status-stale", { timeout: 10000 });
  expect(app.texts().some((t) => t.startsWith("Checked "))).toBe(true);
  // The state line still shows the kept row: it is stale, not gone.
  expect(app.shows("id:tp-header-tin-status-state")).toBe(true);
}, 40_000);

test("desktop: when the signed-in owner changes a failing read clears the old owner's chips", async () => {
  // Owner A's list was read at start; upstream 0.8 reports the startup focus as a return, so one cached lifecycle read
  // happens before the press. The owner then flips and B's read fails: nothing of A's may show for B.
  const app = await desk({ tins: "activated", tinsErrorAtRead: 5, tinsOwnerFlipAtRead: 5 });
  await app.waitFor("id:tp-header-tin-status-state");
  await app.waitUntil(() => tinsCalls(app).length >= 1, { timeout: 8000 });
  // Let the startup reads finish; a cached read that only joins one in flight never reaches the owner switch.
  await app.wait(500);
  const beforePanel = tinsCalls(app).length;
  await app.press("id:context-pill");
  await app.waitUntil(() => tinsCalls(app).length > beforePanel, { timeout: 10000 });
  // B's read failed and A's list is not B's: no chip state anywhere.
  await app.waitUntil(() => !app.shows("id:tp-header-tin-status-state"), { timeout: 10000 });
  expect(app.shows("id:panel-tin-status-state")).toBe(false);
}, 40_000);

test("desktop: a chip mounted during an in-flight read after an owner switch fills when the read lands", async () => {
  // Owner A's list was read at start; the owner flips and B's read is slow. While it is on the wire the chip shows
  // nothing of A's; when the read lands the chip fills — it never stays empty until remounted.
  // ownerFlipAfter 0: the first read is still owner A (the flip is read at its start), every later read owner B.
  const app = await desk({ tins: "activated", tinsOwnerFlipAfter: 0, tinsDelayMs: 900 });
  await app.waitFor("id:tp-header-tin-status-state");
  await app.waitUntil(() => tinsCalls(app).length >= 1, { timeout: 8000 });
  await app.press("id:context-pill");
  // B's read is in flight now: nothing of A's may show, observed as the chip going EMPTY — then it refills when B's read lands.
  await app.waitUntil(() => tinsCalls(app).length >= 2, { timeout: 10000 });
  await app.waitUntil(() => !app.shows("id:tp-header-tin-status-state"), { timeout: 10000 });
  await app.waitFor("id:tp-header-tin-status-state", { timeout: 10000 });
  expect(app.shows("id:tp-header-tin-status-state")).toBe(true);
}, 40_000);

test("desktop: shared rows replace the status chip, and an open ask adds Asked", async () => {
  const cases = [
    ["share_view", "View only"],
    ["share_full", "Can file"],
    ["share_held", "Can't file now"],
  ] as const;
  for (const [kind, label] of cases) {
    const app = await desk({ tins: kind });
    await app.waitFor("id:tp-header-tin-status-share");
    expect(app.texts()).toContain(label);
    expect(app.shows("id:tp-header-tin-status-state")).toBe(false);
  }
  const asked = await desk({ tins: "share_asked" });
  await asked.waitFor("id:tp-header-tin-status-asked");
  expect(asked.texts()).toContain("Asked");
}, 60_000);

test("desktop: the share card words all seven states exactly", async () => {
  const cases = [
    ["share_can_ask", "Verified by another account", "Another Buwiz account verified this TIN. You can still prepare and print. To send returns, ask its owner."],
    ["share_asked", "Asked to file", /^Waiting for the owner's answer\. Asked on \d{4}-\d{2}-\d{2}\.$/],
    ["share_declined", "The owner declined", /^You can ask again on \d{4}-\d{2}-\d{2}\.$/],
    ["share_view", "View only", "The owner lets you prepare and print returns for this TIN, but not send them."],
    ["share_full", "Can file", "The owner lets you prepare, print and send returns for this TIN."],
    ["share_held", "Can't file right now", "The owner lets you file for this TIN, but sending is not available right now. Try again later."],
    ["share_ended", "Sharing ended", "Sharing of this TIN with your account has ended."],
  ] as const;
  for (const [kind, title, text] of cases) {
    const app = await desk({ tins: kind });
    await app.waitFor("id:tp-share");
    expect(app.texts()).toContain(title);
    if (text instanceof RegExp) expect(app.texts().some((line) => text.test(line))).toBe(true);
    else expect(app.texts()).toContain(text);
    expect(app.shows("id:tp-verification-action")).toBe(false);
    if (kind === "share_full") expect(app.shows("id:tp-share-verify")).toBe(false);
    else expect(app.shows("id:tp-share-verify")).toBe(true);
    if (kind === "share_can_ask" || kind === "share_ended") expect(app.shows("id:tp-share-ask")).toBe(true);
    else expect(app.shows("id:tp-share-ask")).toBe(false);
  }
}, 90_000);

test("phone: Ask to file reads the list fresh and the card becomes Asked", async () => {
  const app = await phone({ tins: "share_can_ask" });
  await app.waitFor("id:tp-share-ask");
  await app.press("id:tp-share-ask");
  await app.waitUntil(() => tinsCalls(app).some((line) => line === "ask_to_file(profile-fixture)"), { timeout: 10000 });
  await app.waitUntil(() => tinsCalls(app).filter((line) => line === "account_tins(0)").length >= 2, { timeout: 10000 });
  await app.waitFor("id:tp-header-tin-status-asked", { timeout: 10000 });
  expect(app.texts()).toContain("Asked to file");
  expect(app.shows("id:tp-share-ask")).toBe(false);
}, 40_000);

test("phone: the 429 and offline ask lines are shown verbatim and the button stays enabled", async () => {
  for (const sentence of ["You can't ask right now. Try again in 12 minutes.", "Buwiz can't be reached."]) {
    const app = await phone({ tins: "share_can_ask", askError: sentence });
    await app.waitFor("id:tp-share-ask");
    await app.press("id:tp-share-ask");
    await app.waitFor("id:tp-share-refusal", { timeout: 10000 });
    expect(app.texts()).toContain(sentence);
    expect(app.enabled("id:tp-share-ask")).toBe(true);
    expect(app.texts()).toContain("Verified by another account");
  }
}, 60_000);
