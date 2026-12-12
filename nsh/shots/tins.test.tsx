// Real-window screenshots of the TIN status chips and the Queue sheet (D2): phone, tablet and desktop, light and dark.
// The chips on the tax-profile page in their richest states (Fix with its action, Not activated with the Activate
// button) and the sheet Queue stops on. `just nsh-shots tins` saves ~/BuwizNsh/evidence/tins/*.png. Headless it passes
// without pictures.
import { expect, open, test } from "nsh/test";
import { shoot } from "./shoot";

// No warmForms() here: a test file's own imports run in the CLI's runner, which on `--target macos` has none of
// the app's native modules — `bir/testing` (ebirforms/native) fails the bundle there. The fakes install inside
// each real host from the params.

const ENTRY = "../TaxpayerDemo.tsx";
const FORM_ENTRY = "../FormAnyShot.tsx";
const HOME_ENTRY = "../HomeDemo.tsx";
const QUEUED_ENTRY = "../FormQueuedShot.tsx";

/** Real macOS windows open at the app's configured size; resize them to the requested look before shooting. */
async function openSized(entry: string, options: Parameters<typeof open>[1]) {
  const app = await open(entry, options);
  if (options?.width && options?.height) await app.setViewport(options.width, options.height);
  return app;
}

const SHARE_SEQUENCE = ["share_can_ask", "share_asked", "share_declined", "share_view", "share_full", "share_held", "share_ended"] as const;
const SHARE_TITLES: Record<(typeof SHARE_SEQUENCE)[number], string> = {
  share_can_ask: "Verified by another account",
  share_asked: "Asked to file",
  share_declined: "The owner declined",
  share_view: "View only",
  share_full: "Can file",
  share_held: "Can't file right now",
  share_ended: "Sharing ended",
};
const CHIP_SEQUENCE = ["share_view", "share_full", "share_held", "share_asked"] as const;
const CHIP_LABELS: Record<(typeof CHIP_SEQUENCE)[number], string> = {
  share_view: "View only",
  share_full: "Can file",
  share_held: "Can't file now",
  share_asked: "Asked",
};


/** Phone, tablet and desktop, light and dark. */
const TIN_LOOKS = [
  { name: "phone-light", width: 390, height: 844, platform: "macos", colorScheme: "light" },
  { name: "phone-dark", width: 390, height: 844, platform: "macos", colorScheme: "dark" },
  { name: "tablet-light", width: 834, height: 1112, platform: "macos", colorScheme: "light" },
  { name: "tablet-dark", width: 834, height: 1112, platform: "macos", colorScheme: "dark" },
  { name: "desktop-light", width: 1440, height: 900, platform: "macos", colorScheme: "light" },
  { name: "desktop-dark", width: 1440, height: 900, platform: "macos", colorScheme: "dark" },
] as const;

for (const look of TIN_LOOKS) {
  const size = { width: look.width, height: look.height, platform: look.platform, colorScheme: look.colorScheme };


  test(`sharing cards and profile chips, ${look.name}`, async () => {
    const app = await openSized(ENTRY, { ...size, host: { params: { start: "view=profile", tinsSequence: [...SHARE_SEQUENCE] } } });
    await app.waitFor("id:tp-share", { timeout: 15000 });
    for (const state of SHARE_SEQUENCE) {
      await app.waitUntil(() => app.texts().includes(SHARE_TITLES[state]), { timeout: 12000 });
      await app.wait(150);
      await shoot(app, `tins-${look.name}-share-${state}`);
    }
    expect(app.shows("id:tp-share")).toBe(true);
  }, 120_000);

  test(`sharing chips on home, ${look.name}`, async () => {
    const app = await openSized(ENTRY, { ...size, host: { params: { start: "view=home", tinsSequence: [...CHIP_SEQUENCE] } } });
    await app.waitFor("id:home-dashboard", { timeout: 15000 });
    if (look.height < 1000) await app.scroll("id:main-scroll", 5000);
    for (const state of CHIP_SEQUENCE) {
      await app.waitUntil(() => app.texts().includes(CHIP_LABELS[state]), { timeout: 12000 });
      await app.wait(150);
      await shoot(app, `tins-${look.name}-home-${state}`);
    }
    expect(app.shows("id:home-dashboard")).toBe(true);
  }, 120_000);

  test(`sharing ask refusals, ${look.name}`, async () => {
    const limited = await openSized(ENTRY, { ...size, host: { params: { start: "view=profile", tins: "share_can_ask", askError: "You can't ask right now. Try again in 12 minutes." } } });
    await limited.waitFor("id:tp-share-ask", { timeout: 15000 });
    await limited.press("id:tp-share-ask");
    await limited.waitFor("text:You can't ask right now. Try again in 12 minutes.", { timeout: 8000 });
    await limited.wait(150);
    await shoot(limited, `tins-${look.name}-ask-limited`);

    const offline = await openSized(ENTRY, { ...size, host: { params: { start: "view=profile", tins: "share_can_ask", askError: "Buwiz can't be reached." } } });
    await offline.waitFor("id:tp-share-ask", { timeout: 15000 });
    await offline.press("id:tp-share-ask");
    await offline.waitFor("text:Buwiz can't be reached.", { timeout: 8000 });
    await offline.wait(150);
    await shoot(offline, `tins-${look.name}-ask-offline`);
    expect(offline.shows("id:tp-share-refusal")).toBe(true);
  }, 120_000);

  test(`sharing server refusal on a draft, ${look.name}`, async () => {
    const sentence = "You can view this TIN, but the owner did not allow filing for it.";
    const app = await openSized(QUEUED_ENTRY, { ...size, host: { params: { send: "refused", line: sentence, code: "tin_view_only" } } });
    await app.waitUntil(() => app.texts().includes(sentence), { timeout: 15000 });
    await app.wait(300);
    await shoot(app, `tins-${look.name}-draft-refusal`);
    expect(app.texts()).not.toContain("Open your Buwiz account to fix this: https://account.buwiz.com");
  }, 120_000);

  test(`sharing owner request and confirm, ${look.name}`, async () => {
    const app = await openSized(HOME_ENTRY, { ...size, host: { params: { requests: "three" } } });
    await app.waitFor("id:home-requests", { timeout: 15000 });
    await app.wait(300);
    await shoot(app, `tins-${look.name}-owner-requests`);
    await app.press("id:home-request-ask-3-allow-full");
    await app.waitFor("id:home-request-confirm", { timeout: 8000 });
    await app.wait(150);
    await shoot(app, `tins-${look.name}-owner-confirm`);
    expect(app.shows("id:home-request-confirm-allow")).toBe(true);
  }, 120_000);

  test(`tin chips fix and not-activated, ${look.name}`, async () => {
    const fix = await openSized(ENTRY, { ...size, host: { params: { start: "view=profile", tins: "fix" } } });
    await fix.waitFor("id:tp-verification-fix", { timeout: 15000 });
    await fix.wait(500);
    await shoot(fix, `tins-${look.name}-fix`);

    const notYet = await openSized(ENTRY, { ...size, host: { params: { start: "view=profile", tins: "not_activated" } } });
    await notYet.waitFor("id:tp-verification-activate", { timeout: 15000 });
    await notYet.wait(500);
    await shoot(notYet, `tins-${look.name}-not-activated`);
    expect(notYet.shows("id:tp-verification-activate")).toBe(true);
  }, 120_000);

  test(`queue sheet, ${look.name}`, async () => {
    const app = await openSized(FORM_ENTRY, { ...size, host: { params: { formCode: "2551Q", year: 2025, period: 1, tins: "fix", facts: { eopt_tier: "Micro", tax_classification: "SelfEmployed" } } } });
    await app.waitFor("text:BIR Form 2551Q", { timeout: 15000 });
    await app.press("id:fp-queue");
    // Wide shows the blocker as a dialog, narrow as the phone sheet: either answers the press.
    // The sheet's wrapper is in the tree even closed (zero width): the check is the popup's content, which mounts
    // only when the blocker is open — the dialog's own testID on wide, the shared Close button on the phone sheet.
    const blockedShown = () => app.shows("id:tin-queue-blocked") || app.shows("id:tin-blocked-close");
    // Press past the page's own stops, waiting on the transitions rather than counting a fixed beat.
    for (let i = 0; i < 8 && !blockedShown(); i++) {
      if (app.shows("id:queue-continue")) await app.press("id:queue-continue");
      else await app.press("id:fp-queue");
      await app.waitUntil(() => blockedShown() || app.shows("id:queue-continue"), { timeout: 2000 }).catch(() => {});
    }
    await app.waitUntil(blockedShown, { timeout: 10000 });
    await app.wait(400);
    await shoot(app, `tins-${look.name}-queue-sheet`);
    expect(blockedShown()).toBe(true);
  }, 120_000);
}
