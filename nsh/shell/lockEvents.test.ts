import { expect, test } from "nsh/test";
import { agentLockActive, desktopActionLocks, lifecycleLocks, lifecycleEdgeLocks, lifecycleReturnLocks, lifecycleKeepsSystemPrintUi, lifecycleReturnLocksOnce, lockKeepsSystemPrintUi, lockWithSessionReset, ownerGateForLockState, screenLockLocks, screenLockPoll, wakeLocks } from "./lockEvents";
import { dropNativePrintPreviewReturn, nativePrintPreviewReported, nativePrintPreviewReturn, nativePrintPreviewReturnHeld, keepSystemPrintUiThroughThisLock, nativePrintPreviewShown, nativePrintPreviewUp, releaseKeptSystemPrintUi, systemPrintUi, systemPrintUiKept, systemPrintUiKeptByThisLock, takeNativePrintPreviewReturn } from "../lib/nativePrintPreview";
import { createPreviewHost } from "../screens/print/controller";
import type { PrintEvent } from "../screens/print/native";

const returnOf = (period: number) => ({ view: "form", params: { target: { tin: "00012345300000", formCode: "2551Q", year: 2026, period, mode: "return" } } });

test("mobile background locks; desktop minimising or other background does not", () => {
  expect(lifecycleLocks("background", "ios")).toBe(true);
  expect(lifecycleLocks("background", "android")).toBe(true);
  expect(lifecycleLocks("background", "macos")).toBe(false);
  expect(lifecycleLocks("background", "windows")).toBe(false);
  expect(lifecycleLocks("background", "linux")).toBe(false);
  expect(lifecycleLocks("inactive", "ios")).toBe(false);
});

test("Android returning from any non-active state locks because background can be missed; iOS and desktop returns do not", () => {
  expect(lifecycleReturnLocks("background", "active", "android")).toBe(true);
  expect(lifecycleReturnLocks("background", "active", "ios")).toBe(false);
  expect(lifecycleReturnLocks("inactive", "active", "android")).toBe(true);
  expect(lifecycleReturnLocks("inactive", "active", "ios")).toBe(false);
  expect(lifecycleReturnLocks("active", "active", "android")).toBe(false);
  expect(lifecycleReturnLocks("background", "inactive", "android")).toBe(false);
  expect(lifecycleReturnLocks("background", "active", "macos")).toBe(false);
  expect(lifecycleReturnLocks("inactive", "active", "macos")).toBe(false);
});

test("a transient Android return while the app's own system proof sheet is pending does not lock", () => {
  // The OS proof sheet the app itself raised (owner/biometric) is what made the app inactive: its completion edge is
  // not a return from a hostile background, and locking there wipes the proof's own in-flight PIN so a correct PIN
  // comes back "Wrong PIN" (eBIRForms/eBIRForms#1056). A background return still locks, proof or not.
  expect(lifecycleReturnLocks("inactive", "active", "android", true)).toBe(false);
  expect(lifecycleReturnLocks("inactive", "active", "android", false)).toBe(true);
  expect(lifecycleReturnLocks("background", "active", "android", true)).toBe(true);
  expect(lifecycleReturnLocks("inactive", "active", "ios", true)).toBe(false);
});

test("the Android return from the app's own print preview does not lock; a background return still does", () => {
  // Android's print preview is a translucent activity over the app: the app is inactive under it, and the edge back to
  // active is that preview ending (cancelled or printed). Only that edge is let through, as for the proof sheet.
  expect(lifecycleReturnLocks("inactive", "active", "android", false, true)).toBe(false);
  expect(lifecycleReturnLocks("inactive", "active", "android", false, false)).toBe(true);
  expect(lifecycleReturnLocks("background", "active", "android", false, true)).toBe(true);
  expect(lifecycleReturnLocks("background", "active", "android", true, true)).toBe(true);
  expect(lifecycleLocks("background", "android")).toBe(true);
});

test("the print preview exception holds only while the app's own preview is up for a live request", async () => {
  // The real print host wiring: the controller sets the shared signal only when the Rust side reports this request's
  // sheet up, and clears it when that request ends. Each case reads the return-lock decision Shell.tsx makes.
  nativePrintPreviewShown.set(null);
  const shown = new Set<string>();
  const settles = new Map<string, () => void>();
  const host = createPreviewHost({
    available: false,
    windows: { get: () => null, open: () => { throw new Error("no window on a phone"); } },
    nativePreview: (_key, requestId) => new Promise<void>((resolve) => void settles.set(requestId, () => {
      shown.delete(requestId);
      resolve();
    })),
    nativeShown: (requestId) => shown.has(requestId),
    nativePreviewShown: (key) => nativePrintPreviewShown.set(key),
    print: { closed: () => {}, current: () => true, reset: () => {} },
    previews: { apply: () => {}, get: () => undefined, remove: () => {} },
    route: () => returnOf(3),
    period: () => null,
    chromeVisible: () => true,
    toast: () => {},
    errorText: (error) => String(error),
  });
  const open = (key: string, requestId: string) =>
    host.hear({ kind: "open", key, requestId, title: `BIR Form ${key}`, renderKey: "print-state-v1:test", revision: 1, pages: 1, paper: "A4", paperWidth: 595.28, sheet: "Folio", zoom: 1, message: null } as PrintEvent);
  const poll = () => new Promise<void>((resolve) => setTimeout(resolve, 150));
  const returnLocks = (before: "inactive" | "background" = "inactive") =>
    lifecycleReturnLocks(before, "active", "android", false, nativePrintPreviewUp());

  // No preview of the app's own: another app's print screen, or none, gives no exception.
  expect(returnLocks()).toBe(true);
  // A request whose preview the Rust side has not shown yet gives none either.
  open("2551Q", "request-1");
  await poll();
  expect(returnLocks()).toBe(true);
  // Its preview up: the edge back from it does not lock; a background return still does.
  shown.add("request-1");
  await poll();
  expect(returnLocks()).toBe(false);
  expect(returnLocks("background")).toBe(true);
  // Cancelled or printed: the request ends and so does the exception.
  settles.get("request-1")!();
  await poll();
  expect(returnLocks()).toBe(true);
  // Replaced: a second request ends the first, and the exception waits for the second's own preview.
  open("2551Q", "request-2");
  shown.add("request-2");
  await poll();
  expect(returnLocks()).toBe(false);
  open("1601C", "request-3");
  expect(returnLocks()).toBe(true);
  shown.add("request-3");
  await poll();
  expect(returnLocks()).toBe(false);
  // Leaving the return ends it.
  host.leftReturn(null);
  expect(returnLocks()).toBe(true);
  // A lock (closeAll) ends a preview that is up as well.
  open("2551Q", "request-4");
  shown.add("request-4");
  await poll();
  expect(returnLocks()).toBe(false);
  host.closeAll();
  expect(returnLocks()).toBe(true);
  nativePrintPreviewShown.set(null);
});

test("the print preview's return is let through once, even when the print framework never reports the request's end", async () => {
  // The same call Shell.tsx makes on each lifecycle edge, with the real print host and a request that never settles
  // (the spooler or the print activity died before onFinish).
  nativePrintPreviewShown.set(null);
  dropNativePrintPreviewReturn();
  const shown = new Set<string>();
  const host = createPreviewHost({
    available: false,
    windows: { get: () => null, open: () => { throw new Error("no window on a phone"); } },
    nativePreview: () => new Promise<void>(() => {}),
    nativeShown: (requestId) => shown.has(requestId),
    nativePreviewShown: nativePrintPreviewReported,
    print: { closed: () => {}, current: () => true, reset: () => {} },
    previews: { apply: () => {}, get: () => undefined, remove: () => {} },
    route: () => returnOf(3),
    period: () => null,
    chromeVisible: () => true,
    toast: () => {},
    errorText: (error) => String(error),
  });
  const open = (key: string, requestId: string) =>
    host.hear({ kind: "open", key, requestId, title: `BIR Form ${key}`, renderKey: "print-state-v1:test", revision: 1, pages: 1, paper: "A4", paperWidth: 595.28, sheet: "Folio", zoom: 1, message: null } as PrintEvent);
  const poll = () => new Promise<void>((resolve) => setTimeout(resolve, 150));
  const edge = (before: "inactive" | "background", platform: "android" | "ios" = "android", proofPending = false) =>
    lifecycleReturnLocksOnce(before, "active", platform, proofPending, takeNativePrintPreviewReturn);

  open("2551Q", "request-1");
  shown.add("request-1");
  await poll();
  // A background return with the preview up locks and does not use the preview's return.
  expect(edge("background")).toBe(true);
  expect(nativePrintPreviewUp()).toBe(true);
  // iOS returns never lock and never use it either.
  expect(edge("inactive", "ios")).toBe(false);
  expect(nativePrintPreviewUp()).toBe(true);
  // The preview's own return edge: no lock, and it is used up although the request has not ended.
  expect(edge("inactive")).toBe(false);
  expect(nativePrintPreviewUp()).toBe(false);
  // onFinish never comes: the next inactive-to-active edge locks, and so does every later one.
  await poll();
  expect(edge("inactive")).toBe(true);
  expect(edge("inactive")).toBe(true);
  // With the owner proof sheet pending as well, the edge is let through and the preview's return is still used up.
  open("2551Q", "request-2");
  shown.add("request-2");
  await poll();
  expect(edge("inactive", "android", true)).toBe(false);
  expect(nativePrintPreviewUp()).toBe(false);
  expect(edge("inactive")).toBe(true);
  // A new live request whose preview is up gets its own one return.
  open("1601C", "request-3");
  shown.add("request-3");
  await poll();
  expect(edge("inactive")).toBe(false);
  expect(edge("inactive")).toBe(true);
  host.closeAll();
  nativePrintPreviewShown.set(null);
});

test("the print preview's return token survives the app ending its own request, and only its first edge passes", async () => {
  // The real print host wired as host.tsx wires it, and the decision Shell.tsx makes on each lifecycle change. The app ending
  // a shown request itself (replaced, the return left) dismisses its own preview: that dismissal's edge is the return.
  nativePrintPreviewShown.set(null);
  dropNativePrintPreviewReturn();
  const shown = new Set<string>();
  const settles = new Map<string, () => void>();
  let dismissed = 0;
  const host = createPreviewHost({
    available: false,
    windows: { get: () => null, open: () => { throw new Error("no window on a phone"); } },
    nativePreview: (_key, requestId) => new Promise<void>((resolve) => void settles.set(requestId, resolve)),
    dismissNative: () => void dismissed++,
    nativeShown: (requestId) => shown.has(requestId),
    nativePreviewShown: nativePrintPreviewReported,
    print: { closed: () => {}, current: () => true, reset: () => {} },
    previews: { apply: () => {}, get: () => undefined, remove: () => {} },
    route: () => returnOf(3),
    period: () => null,
    chromeVisible: () => true,
    toast: () => {},
    errorText: (error) => String(error),
  });
  const open = (key: string, requestId: string) =>
    host.hear({ kind: "open", key, requestId, title: `BIR Form ${key}`, renderKey: "print-state-v1:test", revision: 1, pages: 1, paper: "A4", paperWidth: 595.28, sheet: "Folio", zoom: 1, message: null } as PrintEvent);
  const poll = () => new Promise<void>((resolve) => setTimeout(resolve, 150));
  const edge = (before: "active" | "inactive" | "background", now: "active" | "inactive" | "background" = "active", platform: "android" | "ios" = "android") =>
    lifecycleEdgeLocks(before, now, platform, false, nativePrintPreviewReturn);

  // Replace of a SHOWN preview: the newer request ends it and the app dismisses it; that edge does not lock, and the
  // replacing request is still live (its own preview comes up afterwards and gives its own return).
  open("2551Q", "request-1");
  shown.add("request-1");
  await poll();
  expect(edge("active", "inactive")).toBe(false);
  open("1601C", "request-2");
  expect(dismissed).toBe(1);
  expect(nativePrintPreviewUp()).toBe(false);
  expect(nativePrintPreviewReturnHeld()).toBe(true);
  expect(edge("inactive")).toBe(false);
  expect(nativePrintPreviewReturnHeld()).toBe(false);
  shown.add("request-2");
  await poll();
  expect(nativePrintPreviewShown()).toBe("1601C");
  expect(nativePrintPreviewReturnHeld()).toBe(true);
  // Leaving the return with a shown preview: the app dismisses it; that edge does not lock, the next one does.
  host.leftReturn(null);
  expect(dismissed).toBe(2);
  expect(nativePrintPreviewUp()).toBe(false);
  expect(edge("inactive")).toBe(false);
  expect(edge("inactive")).toBe(true);
  // A background return with the token set locks and drops it: the return from background locks too.
  open("2551Q", "request-3");
  shown.add("request-3");
  await poll();
  expect(nativePrintPreviewReturnHeld()).toBe(true);
  expect(edge("inactive", "background")).toBe(true);
  expect(nativePrintPreviewReturnHeld()).toBe(false);
  expect(edge("background")).toBe(true);
  expect(edge("inactive")).toBe(true);
  // A preview that was never shown leaves no token: the app ending it (replaced, the return left) gives no free edge.
  host.closeAll();
  open("2551Q", "request-4");
  await poll();
  open("1601C", "request-5");
  expect(edge("inactive")).toBe(true);
  host.leftReturn(null);
  expect(nativePrintPreviewReturnHeld()).toBe(false);
  expect(edge("inactive")).toBe(true);
  // iOS never reads it: its edges never lock and leave the token alone.
  open("2551Q", "request-6");
  shown.add("request-6");
  await poll();
  expect(edge("inactive", "active", "ios")).toBe(false);
  expect(nativePrintPreviewReturnHeld()).toBe(true);
  host.closeAll();
  dropNativePrintPreviewReturn();
  nativePrintPreviewShown.set(null);
});

test("a wake count change locks; the first read and no change do not", () => {
  expect(wakeLocks(0, 0)).toBe(false);
  expect(wakeLocks(4, 5)).toBe(true);
});

test("the first screen-lock count is only the baseline; a later change locks", () => {
  expect(screenLockLocks(null, 0)).toBe(false);
  expect(screenLockLocks(2, 2)).toBe(false);
  expect(screenLockLocks(2, 3)).toBe(true);
});

test("close, hide and quit lock; minimise alone does not", () => {
  expect(desktopActionLocks("close")).toBe(true);
  expect(desktopActionLocks("hide")).toBe(true);
  expect(desktopActionLocks("quit")).toBe(true);
  expect(desktopActionLocks("minimize")).toBe(false);
});

test("a filing-file credential never maps to Set PIN, and pinIsSet follows the owner PIN", () => {
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: true, has_credential: true, unlocked: false })).toEqual({ gate: "locked", pinIsSet: true });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: true, unlocked: false })).toEqual({ gate: "locked", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: false, unlocked: false })).toEqual({ gate: "set", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: true, needs_totp: true, totp_proven: false, unlocked: false })).toEqual({ gate: "locked", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: false, has_credential: true, needs_totp: true, totp_proven: true, unlocked: false })).toEqual({ gate: "set", pinIsSet: false });
  expect(ownerGateForLockState({ room_open: true, store_lost: false, has_pin: null, has_credential: false, unlocked: false })).toEqual({ gate: "locked", pinIsSet: false });
});

test("a locked older-file first PIN asks for proof until one is fresh; NoLock keeps today's Set PIN", () => {
  const base = { room_open: true, store_lost: false, has_pin: false, has_credential: false, unlocked: false };
  expect(ownerGateForLockState({ ...base, first_pin_proof_required: true, first_pin_proof_proven: false })).toEqual({ gate: "prove", pinIsSet: false });
  expect(ownerGateForLockState({ ...base, first_pin_proof_required: true, first_pin_proof_proven: true })).toEqual({ gate: "set", pinIsSet: false });
  expect(ownerGateForLockState({ ...base, first_pin_proof_required: true, first_pin_proof_proven: false, unlocked: true })).toEqual({ gate: "set", pinIsSet: false });
  expect(ownerGateForLockState({ ...base, first_pin_proof_required: false, first_pin_proof_proven: false })).toEqual({ gate: "set", pinIsSet: false });
});

test("the agent is locked during an owner lock", () => {
  expect(agentLockActive({ booted: true, cloudLocked: false, appLocked: false, ownerGate: "locked" })).toBe(true);
  expect(agentLockActive({ booted: true, cloudLocked: false, appLocked: false, ownerGate: "open" })).toBe(false);
});

test("a successful owner lock resets session screens; no lock does not", () => {
  let resets = 0;
  expect(lockWithSessionReset(() => false, () => resets++)).toBe(false);
  expect(resets).toBe(0);
  expect(lockWithSessionReset(() => true, () => resets++)).toBe(true);
  expect(resets).toBe(1);
});


test("the desktop screen-lock poll keeps the first count as baseline and calls the owner lock only on a later change", () => {
  const locks: string[] = [];
  const lock = () => locks.push("lock");
  expect(screenLockPoll(null, 4, lock)).toBe(4);
  expect(screenLockPoll(4, 4, lock)).toBe(4);
  expect(locks).toEqual([]);
  expect(screenLockPoll(4, 5, lock)).toBe(5);
  expect(locks).toEqual(["lock"]);
});

test("only Android's background lock while the print preview's return token is held keeps the system print UI", async () => {
  // What covers the app then is that print UI's own next screen (Save as PDF's file picker, the printer list) or Home.
  expect(lockKeepsSystemPrintUi("background", "android", true)).toBe(true);
  expect(lockKeepsSystemPrintUi("background", "android", false)).toBe(false);
  expect(lockKeepsSystemPrintUi("inactive", "android", true)).toBe(false);
  expect(lockKeepsSystemPrintUi("active", "android", true)).toBe(false);
  expect(lockKeepsSystemPrintUi("background", "ios", true)).toBe(false);
  expect(lockKeepsSystemPrintUi("background", "macos", true)).toBe(false);
  // The keep holds for every close the lock causes in its own turn, and is gone once that turn is over.
  expect(systemPrintUiKeptByThisLock()).toBe(false);
  keepSystemPrintUiThroughThisLock();
  expect(systemPrintUiKeptByThisLock()).toBe(true);
  expect(systemPrintUiKeptByThisLock()).toBe(true);
  await new Promise<void>((resolve) => setTimeout(resolve, 0));
  expect(systemPrintUiKeptByThisLock()).toBe(false);
});

test("a lock that keeps the system print UI leaves the shown preview to the print framework; every other close dismisses", async () => {
  nativePrintPreviewShown.set(null);
  dropNativePrintPreviewReturn();
  const shown = new Set<string>();
  const settles = new Map<string, () => void>();
  const calls: string[] = [];
  let toasts = 0;
  const host = createPreviewHost({
    available: false,
    windows: { get: () => null, open: () => { throw new Error("no window on a phone"); } },
    nativePreview: (_key, requestId) => new Promise<void>((resolve) => void settles.set(requestId, () => {
      shown.delete(requestId);
      resolve();
    })),
    dismissNative: () => void calls.push("dismiss"),
    nativeShown: (requestId) => shown.has(requestId),
    nativePreviewShown: nativePrintPreviewReported,
    print: {
      closed: (key, requestId) => void calls.push(`closed ${key} ${requestId}`),
      current: () => true,
      reset: () => void calls.push("reset"),
      keptThroughLock: (key, requestId) => void calls.push(`kept ${key} ${requestId}`),
      resetKeepingNative: () => void calls.push("reset keeping native"),
    },
    previews: { apply: () => {}, get: () => undefined, remove: () => {} },
    route: () => returnOf(3),
    period: () => null,
    chromeVisible: () => true,
    toast: () => void toasts++,
    errorText: (error) => String(error),
  });
  const open = (key: string, requestId: string) =>
    host.hear({ kind: "open", key, requestId, title: `BIR Form ${key}`, renderKey: "print-state-v1:test", revision: 1, pages: 1, paper: "A4", paperWidth: 595.28, sheet: "Folio", zoom: 1, message: null } as PrintEvent);
  const poll = () => new Promise<void>((resolve) => setTimeout(resolve, 150));

  // The keeping lock: the shown request is handed to keptThroughLock, the session reset keeps it, nothing is dismissed, and the
  // app forgets it (no marker).
  open("2551Q", "request-1");
  shown.add("request-1");
  await poll();
  const toastsBefore = toasts;
  calls.length = 0;
  host.closeAll({ keepSystemPrintUi: true });
  expect(calls).toEqual(["kept 2551Q request-1", "reset keeping native"]);
  expect(nativePrintPreviewUp()).toBe(false);
  // The same lock's next close in that turn (its session reset, then the frame going away) keeps it as well.
  host.closeAll({ keepSystemPrintUi: true });
  expect(calls).toEqual(["kept 2551Q request-1", "reset keeping native", "reset keeping native"]);
  calls.length = 2;
  // The print framework finishes later (Save as PDF written, or the job cancelled): its end leaves nothing behind in the app.
  settles.get("request-1")!();
  await poll();
  expect(nativePrintPreviewShown()).toBe(null);
  expect(toasts).toBe(toastsBefore);
  expect(calls).toEqual(["kept 2551Q request-1", "reset keeping native"]);
  // Any other close dismisses as before.
  open("2551Q", "request-2");
  shown.add("request-2");
  await poll();
  calls.length = 0;
  host.closeAll();
  expect(calls).toEqual(["closed 2551Q request-2", "dismiss", "reset"]);
  dropNativePrintPreviewReturn();
  nativePrintPreviewShown.set(null);
});

test("a preview kept through a lock stays kept through the system print UI's next screens until the app is active again", () => {
  dropNativePrintPreviewReturn();
  releaseKeptSystemPrintUi();
  // Shell's round for one lifecycle change: decide, let the edge drop the token, keep when the lock keeps.
  const round = (now: "active" | "inactive" | "background") => {
    const keeps = lifecycleKeepsSystemPrintUi(now, "android", systemPrintUi);
    if (now === "background") dropNativePrintPreviewReturn();
    if (keeps) keepSystemPrintUiThroughThisLock();
    return keeps;
  };
  // The preview is up (token held); the printer list sends the app to the background: kept.
  nativePrintPreviewReported("2551Q");
  expect(round("background")).toBe(true);
  expect(systemPrintUiKept()).toBe(true);
  // Back to the preview (Android reports inactive), then Save as PDF's file picker: still kept, though the token is gone.
  expect(round("inactive")).toBe(false);
  expect(nativePrintPreviewReturnHeld()).toBe(false);
  expect(round("background")).toBe(true);
  // Backing out of the picker and saving again: kept once more.
  expect(round("inactive")).toBe(false);
  expect(round("background")).toBe(true);
  // The app active again ends it: the next background switch locks and closes as before.
  expect(round("active")).toBe(false);
  expect(systemPrintUiKept()).toBe(false);
  expect(round("background")).toBe(false);
  // A lock that does not keep (wake, screen lock) ends it as well.
  nativePrintPreviewReported("2551Q");
  expect(round("background")).toBe(true);
  releaseKeptSystemPrintUi();
  expect(systemPrintUiKept()).toBe(false);
  expect(round("inactive")).toBe(false);
  expect(round("background")).toBe(false);
  // iOS never keeps.
  nativePrintPreviewReported("2551Q");
  expect(lifecycleKeepsSystemPrintUi("background", "ios", systemPrintUi)).toBe(false);
  dropNativePrintPreviewReturn();
  nativePrintPreviewShown.set(null);
});
