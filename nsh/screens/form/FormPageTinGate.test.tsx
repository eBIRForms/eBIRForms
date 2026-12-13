// The Queue TIN gate (D2): before a return is queued the page asks the account (max_age 0). A fresh, complete list that
// says this TIN and branch is not activated — pending, fix or not on the account — stops Queue on a sheet with the
// status, the message and the action, and NOTHING is queued. A stale, incomplete or unreadable list lets Queue go
// ahead as today. FormPageAny.tsx fakes the list and records the host calls.
import { tinKeyParts } from "../taxpayer/tins";
import { expect, open, test } from "nsh/test";
import { warmForms } from "../../bir/testing";

const ENTRY = "./FormPageAny.tsx";
const DESKTOP = { width: 1440, height: 900, platform: "macos" as const };

warmForms();

interface App {
  texts: () => string[];
  shows: (sel: string) => boolean;
  enabled: (sel: string) => boolean;
  press: (sel: string) => Promise<void>;
  type: (sel: string, text: string) => Promise<void>;
  submit: (sel: string) => Promise<void>;
  keyboard: { press: (keys: string) => Promise<void> };
  waitFor: (sel: string, opts?: object) => Promise<void>;
  waitUntil: (fn: () => boolean, opts?: object) => Promise<void>;
}


/** Presses Queue past the page's own stops until the first account_tins(0) read starts. */
async function pressToRead(app: App): Promise<void> {
  for (let i = 0; i < 12; i++) {
    if (tinsCalls(app).some((c) => c === "account_tins(0)")) return;
    if (app.shows("id:queue-continue")) await app.press("id:queue-continue");
    else await app.press("id:fp-queue");
    await new Promise((r) => setTimeout(r, 200));
  }
}

/** Waits until Queue's next transition shows (the sheet, the page's own Continue, or the host queue call), then
 * answers which; a beat at a time, never a blind fixed sleep. */
async function nextQueueStep(app: App): Promise<"sheet" | "continue" | "queued" | "none"> {
  for (let i = 0; i < 40; i++) {
    if (app.shows("id:tin-queue-blocked")) return "sheet";
    if (tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))) return "queued";
    if (app.shows("id:queue-continue")) return "continue";
    await new Promise((r) => setTimeout(r, 100));
  }
  return "none";
}

/** Presses Queue past the page's own stops until the gate sheet or the host answers, each press after a seen transition. */
async function queueToGate(app: App): Promise<void> {
  for (let i = 0; i < 8; i++) {
    const step = await nextQueueStep(app);
    if (step === "sheet" || step === "queued") return;
    if (step === "continue") await app.press("id:queue-continue");
    else await app.press("id:fp-queue");
  }
}

function tinsCalls(app: App): string[] {
  return app.texts().filter((t) => t.startsWith("tins ")).map((t) => t.slice("tins ".length));
}

/** Opens 2551Q with the tins fake and presses Queue past the page's own stops until the gate or the host answers. */
async function pageAndQueue(tins: string, extra: Record<string, unknown> = {}): Promise<App> {
  const app = (await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "2551Q", year: 2025, period: 1, tins, facts: { eopt_tier: "Micro", tax_classification: "SelfEmployed" }, ...extra } } })) as unknown as App;
  await app.waitFor("text:BIR Form 2551Q");
  await app.press("id:fp-queue");
  return app;
}

test("desktop: a fresh complete list saying not_activated stops Queue on the sheet and nothing is queued", async () => {
  const app = await pageAndQueue("not_activated");
  // The page's own notes may stop Queue first; press past them until the gate sheet or the host call.
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  // The list was asked at max_age 0 and no queue verb ever ran.
  expect(tinsCalls(app)).toContain("account_tins(0)");
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
  // The sheet names the status and offers Close; the not-activated row has no message and no action link.
  expect(app.texts()).toContain("This TIN is not activated");
  expect(app.shows("id:tin-blocked-close")).toBe(true);
  await app.press("id:tin-blocked-close");
  await app.waitFor("id:tin-queue-blocked", { state: "gone" });
}, 40_000);

test("desktop: a fresh complete list saying pending stops Queue with the row's message", async () => {
  const app = await pageAndQueue("pending");
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(app.texts()).toContain("This TIN is waiting to be verified");
  expect(app.texts()).toContain("Buwiz is verifying this TIN. It usually takes a day.");
}, 40_000);

test("desktop: a fix row shows its action on the sheet", async () => {
  const app = await pageAndQueue("fix");
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(app.texts()).toContain("This TIN needs a step on your account");
  expect(app.texts()).toContain("The registered name does not match. Check it on your account.");
  expect(app.shows("id:tin-blocked-action")).toBe(true);
}, 40_000);

test("desktop: an activated TIN queues as today", async () => {
  const app = await pageAndQueue("activated");
  await queueToGate(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue")), { timeout: 15000 });
  expect(app.shows("id:tin-queue-blocked")).toBe(false);
}, 40_000);

test("desktop: a stale list lets Queue go ahead", async () => {
  const app = await pageAndQueue("stale");
  await queueToGate(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue")), { timeout: 15000 });
  expect(app.shows("id:tin-queue-blocked")).toBe(false);
}, 40_000);

test("desktop: an incomplete list lets Queue go ahead", async () => {
  const app = await pageAndQueue("incomplete");
  await queueToGate(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue")), { timeout: 15000 });
  expect(app.shows("id:tin-queue-blocked")).toBe(false);
}, 40_000);

test("desktop: an unreadable list lets Queue go ahead", async () => {
  const app = await pageAndQueue("error");
  await queueToGate(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue")), { timeout: 15000 });
  expect(app.shows("id:tin-queue-blocked")).toBe(false);
}, 40_000);

test("desktop: a good list then an error at Queue lets it through", async () => {
  // The first Queue read answers fine and stops on the sheet (the list says not_activated). After the sheet is
  // dismissed the server errors: the kept list must not be read as fresh — the gate uses this call's answer, or
  // null when it threw, and null lets Queue go ahead as today.
  const app = await pageAndQueue("not_activated", { tinsErrorAfter: 1 });
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  await app.press("id:tin-blocked-close");
  await app.waitFor("id:tin-queue-blocked", { state: "gone" });
  await queueToGate(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue")), { timeout: 10000 });
  expect(app.shows("id:tin-queue-blocked")).toBe(false);
}, 40_000);

test("desktop: a double Queue press inside the account read queues once, not twice", async () => {
  const app = await pageAndQueue("activated");
  // Press again at once: the first press's account read is still on the wire, so this press must not start a second queue.
  await app.press("id:fp-queue").catch(() => {});
  await app.press("id:fp-queue").catch(() => {});
  for (let i = 0; i < 8; i++) {
    const step = await nextQueueStep(app);
    if (step === "queued") break;
    if (step === "continue") await app.press("id:queue-continue");
  }
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue")), { timeout: 10000 });
  await new Promise((r) => setTimeout(r, 1500));
  const queued = tinsCalls(app).filter((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"));
  expect(queued.length).toBe(1);
}, 40_000);

test("the gate key normalizes a legacy 12-digit tin (root plus 3-digit branch) to the row's 5-digit branch", () => {
  expect(tinKeyParts("000123453000")).toEqual(["000123453", "00000"]);
  expect(tinKeyParts("00012345300000")).toEqual(["000123453", "00000"]);
  expect(tinKeyParts("00012345300123")).toEqual(["000123453", "00123"]);
  expect(tinKeyParts("000123453123")).toEqual(["000123453", "00123"]);
});


test("desktop: after the account owner changes a failing read clears the old list and Queue goes ahead", async () => {
  // Owner A's list stopped the first Queue on the sheet; then the owner changes and B's read fails: nothing of A's
  // may answer for B, so the second Queue goes ahead.
  const app = await pageAndQueue("not_activated", { tinsErrorAfter: 1, tinsOwnerFlipAfter: 1 });
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  await app.press("id:tin-blocked-close");
  await app.waitFor("id:tin-queue-blocked", { state: "gone" });
  await queueToGate(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue")), { timeout: 10000 });
  expect(app.shows("id:tin-queue-blocked")).toBe(false);
}, 40_000);

test("desktop: an amount typed during the account read drops the press with its reason, nothing queued", async () => {
  // What the read checked was the draft as the press saw it. An edit during the read is not in it, and 2551Q queues
  // the STORED row: queueing anyway would file what the screen never showed. The press drops with a toast instead.
  const app = await pageAndQueue("activated", { tinsDelayMs: 2500, openParts: "all", observeLeave: true });
  await pressToRead(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c === "account_tins(0)"), { timeout: 10000 });
  await app.type("id:fp-frm2551Qv2018:txt15", "100");
  // #682: the typing is no edit of the draft until the box is left. This first path is the filer's own leave:
  // Tab blurs the box natively while the read is still on the wire, and the gate must catch the write it stages.
  await app.keyboard.press("tab");
  await app.waitUntil(() => app.texts().some((t) => /blurs .*frm2551Qv2018:txt15/.test(t)), { timeout: 5000 });
  await app.waitUntil(() => app.texts().some((t) => t.includes("Queue was stopped")), { timeout: 12000 });
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
}, 40_000);

test("desktop: focused amount text during the account read stops Queue, nothing queued", async () => {
  // The box is never left: the read's own forced leave is the first leave, and the generation it stages must stop the press.
  const app = await pageAndQueue("activated", { tinsDelayMs: 2500, openParts: "all" });
  await pressToRead(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c === "account_tins(0)"), { timeout: 10000 });
  await app.type("id:fp-frm2551Qv2018:txt15", "100");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Queue was stopped")), { timeout: 12000 });
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
}, 40_000);

test("desktop: control-local amount typing during the account read reaches the return before the queue decision", async () => {
  // #744(a): app.type leaves the keys in the box. The account read must not let Queue read an older stored row:
  // the forced leave commits the typed amount first, and the generation change drops this press instead.
  const app = await pageAndQueue("activated", { tinsDelayMs: 2500, openParts: "all", probeKey: "frm2551Qv2018:txt15" });
  await pressToRead(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c === "account_tins(0)"), { timeout: 10000 });
  await app.type("id:fp-frm2551Qv2018:txt15", "100");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Queue was stopped")), { timeout: 12000 });
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
  await app.waitUntil(() => app.texts().some((t) => t === "probe 100.00"), { timeout: 5000 });
}, 40_000);

test("desktop: a switch to the filed original during the account read queues nothing", async () => {
  // "View the filed original" opens the SAME form, period and TIN in another mode. What the read answered was the
  // draft's activation, not the filed original's: nothing queues, nothing blocks.
  const app = await pageAndQueue("activated", { tinsDelayMs: 1200, swapFiledOriginalOnTinsRead: true });
  // Press through the page's own stops until the account read starts; the swap fires the moment it does.
  for (let i = 0; i < 10; i++) {
    if (tinsCalls(app).some((c) => c === "account_tins(0)")) break;
    if (app.shows("id:queue-continue")) await app.press("id:queue-continue");
    else await app.press("id:fp-queue");
    await new Promise((r) => setTimeout(r, 200));
  }
  await app.waitUntil(() => tinsCalls(app).some((c) => c === "account_tins(0)"), { timeout: 10000 });
  await new Promise((r) => setTimeout(r, 3000));
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
  expect(app.shows("id:tin-queue-blocked")).toBe(false);
}, 40_000);

test("desktop: a switch to another return during the account read queues nothing", async () => {
  // The press checks the pressed target's TIN; while the slow read is on the wire the page opens another return.
  // What the read answered was for a target the page no longer shows: nothing is queued, nothing is blocked.
  const app = await pageAndQueue("not_activated", { tinsDelayMs: 1200, swapTargetOnTinsRead: true });
  // The overlap is real only when both halves are observed: the account read started, and the page switched.
  await pressToRead(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c === "account_tins(0)"), { timeout: 10000 });
  // The switch completing is observed in the readout: the other period of the same form is open now.
  await app.waitUntil(() => tinsCalls(app).some((c) => c === "swap-target-opened" || c.startsWith("swap-target-error")), { timeout: 10000 });
  await new Promise((r) => setTimeout(r, 2500));
  expect(app.shows("id:tin-queue-blocked")).toBe(false);
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
}, 40_000);

test("desktop: the Queue button is enabled again after a blocked sheet is closed", async () => {
  const app = await pageAndQueue("not_activated");
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  await app.press("id:tin-blocked-close");
  await app.waitFor("id:tin-queue-blocked", { state: "gone" });
  await app.waitUntil(() => app.enabled("id:fp-queue"), { timeout: 8000 });
  expect(app.enabled("id:fp-queue")).toBe(true);
}, 40_000);

test("desktop: a reopen of the same return during the account read still queues", async () => {
  // A reopen builds a NEW target object for the same return: the press must not be dropped for that — what the read
  // answered is still this return's TIN.
  const app = await pageAndQueue("activated", { tinsDelayMs: 1000, reopenOnTinsRead: true });
  await pressToRead(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue")), { timeout: 12000 });
}, 40_000);

test("desktop: a radio pick during the account read drops the press, nothing queued", async () => {
  // A choose-path edit (a select, checkbox or radio) commits at once, so the stored row or the draft already holds it:
  // queueing anyway would file a return the press's checks never saw. editSeq moves for it as for typed text.
  const app = await pageAndQueue("activated", { tinsDelayMs: 2500, pickOnTinsRead: "frm2551Qv2018:amendedRtn_1" });
  await pressToRead(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c === "account_tins(0)"), { timeout: 10000 });
  await app.waitUntil(() => app.texts().some((t) => t.includes("Queue was stopped")), { timeout: 12000 });
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
}, 40_000);

test("desktop: a draft-path form with an amount typed during the read drops the press too", async () => {
  // 1601FQ is not a period-path form: it queues s.draft. A typed amount during the read is in the draft the host
  // would file, but the press's checks and the account read were for the return without it: the press drops.
  const app = (await open(ENTRY, { ...DESKTOP, host: { params: { formCode: "1601FQ", year: 2025, period: 1, tins: "activated", tinsDelayMs: 2500, typeOnTinsRead: { "frm1601FQv2018:txt14": "100" }, facts: { eopt_tier: "Micro", tax_classification: "SelfEmployed" } } } })) as unknown as App;
  await app.waitFor("text:BIR Form 1601FQ");
  await app.press("id:fp-queue");
  await pressToRead(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c === "account_tins(0)"), { timeout: 10000 });
  await app.waitUntil(() => app.texts().some((t) => t.includes("Queue was stopped")), { timeout: 12000 });
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
}, 40_000);

test("desktop: the send line keeps the drop reason until the next press", async () => {
  // The toast is transient and can be missed on a phone: the line stays until Queue is pressed again.
  const app = await pageAndQueue("activated", { tinsDelayMs: 2500, typeOnTinsRead: { "frm2551Qv2018:txt15": "100" } });
  await pressToRead(app);
  await app.waitUntil(() => app.shows("id:fp-queue-drop"), { timeout: 15000 });
  expect(app.texts().some((t) => t.includes("Not queued: the return changed. Press Queue again."))).toBe(true);
  // The next press clears the line (and reads the account again, the note gone whether it ends queued or blocked):
  // press past the page's own confirm until it goes, each press after a seen transition, never a fixed sleep.
  for (let i = 0; i < 8 && app.shows("id:fp-queue-drop"); i++) {
    const confirm = app.shows("id:queue-continue");
    await app.press(confirm ? "id:queue-continue" : "id:fp-queue");
    await app.waitUntil(() => !app.shows("id:fp-queue-drop") || app.shows("id:queue-continue") !== confirm || tinsCalls(app).filter((c) => c === "account_tins(0)").length > 1, { timeout: 8000 }).catch(() => undefined);
  }
  expect(app.shows("id:fp-queue-drop")).toBe(false);
}, 40_000);

test("desktop: a press that stops before the account read still clears the old drop reason", async () => {
  // PRRT_kwDOTl0gjM69BCMd: the note names the LAST stop. A press stopped by the page's own validation confirm —
  // before any account read — must not leave "Press Queue again" showing for a stop that was not the edit one.
  const app = await pageAndQueue("activated", { tinsDelayMs: 2500, typeOnTinsRead: { "frm2551Qv2018:txt15": "100" } });
  await pressToRead(app);
  await app.waitUntil(() => app.shows("id:fp-queue-drop"), { timeout: 15000 });
  const readsBefore = tinsCalls(app).filter((c) => c === "account_tins(0)").length;
  // One press, no Continue answered: it stops on the page's own validation confirm, before the account is read again.
  await app.press("id:fp-queue");
  await app.waitUntil(() => app.shows("id:queue-continue"), { timeout: 8000 });
  expect(tinsCalls(app).filter((c) => c === "account_tins(0)").length).toBe(readsBefore);
  expect(app.shows("id:fp-queue-drop")).toBe(false);
}, 40_000);


test("desktop: a TIN another account verified says so, not that it is not activated", async () => {
  const app = await pageAndQueue("share_can_ask");
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(app.texts()).toContain("Verified by another account");
  expect(app.texts()).toContain("Another Buwiz account verified this TIN. You can still prepare and print. To send returns, ask its owner.");
  expect(app.texts()).not.toContain("This TIN is not activated");
}, 40_000);

test("desktop: an open or declined ask says what happened to it", async () => {
  const asked = await pageAndQueue("share_asked");
  await queueToGate(asked);
  await asked.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(asked.texts()).toContain("Asked to file");
  expect(asked.texts()).toContain("Waiting for the owner's answer.");
  expect(asked.texts()).not.toContain("This TIN is not activated");

  const declined = await pageAndQueue("share_declined");
  await queueToGate(declined);
  await declined.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(declined.texts()).toContain("The owner declined");
  expect(declined.texts().some((line) => line.startsWith("You can ask again on "))).toBe(true);
  expect(declined.texts()).not.toContain("This TIN is not activated");
}, 60_000);

test("desktop: an activated row that cannot send says so truthfully", async () => {
  const app = await pageAndQueue("activated_cannot_send");
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(app.texts()).toContain("You can't file for this TIN right now");
  expect(app.texts()).not.toContain("This TIN is not activated");
}, 40_000);

test("desktop: view only blocks Queue with the share sentence and queues nothing", async () => {
  const app = await pageAndQueue("share_view");
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(app.texts()).toContain("You can't file for this TIN");
  expect(app.texts()).toContain("You can view this TIN, but the owner did not allow filing for it.");
  expect(app.shows("id:tin-blocked-action")).toBe(false);
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
}, 40_000);

test("desktop: a file share that cannot send now blocks Queue with its neutral sentence", async () => {
  const app = await pageAndQueue("share_held");
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(app.texts()).toContain("You can't file for this TIN right now");
  expect(app.texts()).toContain("Sending for this TIN is not available right now. Try again later.");
  expect(app.shows("id:tin-blocked-action")).toBe(false);
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
}, 40_000);

test("desktop: a file share that reads activated but cannot send still blocks Queue", async () => {
  const app = await pageAndQueue("share_held_ready");
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(app.texts()).toContain("You can't file for this TIN right now");
  expect(app.texts()).toContain("Sending for this TIN is not available right now. Try again later.");
  expect(tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue"))).toBe(false);
}, 40_000);

test("desktop: a TIN that can be filed queues as an activated one", async () => {
  const app = await pageAndQueue("share_full");
  await queueToGate(app);
  await app.waitUntil(() => tinsCalls(app).some((c) => c.startsWith("queue_form_draft") || c.startsWith("screen_form_queue")), { timeout: 15000 });
  expect(app.shows("id:tin-queue-blocked")).toBe(false);
}, 40_000);

test("desktop: an ended share blocks Queue with the ended sentence", async () => {
  const app = await pageAndQueue("share_ended");
  await queueToGate(app);
  await app.waitFor("id:tin-queue-blocked", { timeout: 10000 });
  expect(app.texts()).toContain("You can't file for this TIN");
  expect(app.texts()).toContain("Sharing of this TIN with your account has ended.");
  expect(app.shows("id:tin-blocked-action")).toBe(false);
}, 40_000);
