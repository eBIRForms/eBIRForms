// The print preview host's decisions, with its world handed in (windows, the Rust side, the store, the frame), so a plain test plays
// every order of events. host.tsx wires the real ones and owns the effects; nothing here draws.
//
// One preview per form code on the Rust side (it keys by code), one window per RETURN here: the window's id carries the return it was
// asked on (form, TIN, year, period). A request for another return of the same form never lands in a window that is closing for the
// last one, and a window that was ended from this side never speaks for a newer one: its late close event finds another owner and
// does nothing (it used to tell Rust the preview was closed, which deleted the new preview's files).
import { UNAVAILABLE, type RouteLike, formIdentity, previewTitle, windowId } from "./titles";
import type { PrintEvent } from "./native";

export { UNAVAILABLE };

/** What a preview window is, as the host uses it. */
export interface WindowLike {
  close(): void;
  focus(): void;
  set(attributes: { title: string }): void;
  /** Hears the window close, whoever closed it. */
  on(event: "close", listener: () => void): void;
}

/** The world the host acts in. */
export interface HostDeps {
  /** This device can open a second window (a desktop). */
  available: boolean;
  /** System preview instead of a second window (Android); the document is a snapshot. */
  androidPreview?(key: string, title: string, requestId: string): Promise<void>;
  windows: {
    get(id: string): WindowLike | null;
    /** Opens the window of `id` showing the preview of `key`; throws when it cannot. */
    open(id: string, title: string, key: string): WindowLike;
    /** The first window opened: the main window closing must take the previews with it. */
    onFirstOpen?(): void;
  };
  /**
   * This device previews in the system's own print sheet (iOS) instead of a window: shows it for `key` (the Rust side makes the PDF
   * first) and settles once the sheet is dismissed or finished. Absent where previews are windows.
   */
  nativePreview?(key: string, requestId: string): Promise<void>;
  /** Takes down the system's print sheet if it is up (with `nativePreview`). */
  dismissNative?(): void;
  /** Whether the Rust side has this exact request's system print sheet up (iOS). */
  nativeShown?(requestId: string): boolean;
  /** The system print sheet is really up, or has ended: host.tsx mirrors this for the e2e tree. */
  nativePreviewShown?(shown: boolean): void;
  /** The Rust side: the window of `key` is gone (it deletes the files). */
  print: { closed(key: string, requestId?: string): void; current?(key: string, requestId: string): boolean; reset?(): void };
  previews: { apply(event: PrintEvent, title?: string): void; get(key: string): unknown; remove(key: string): void };
  /** The route on screen now (not a tracked read). */
  route(): RouteLike;
  /** The period of the return on screen, as the sidebar says it ("Q1 2026"), or null. */
  period(): string | null;
  /** The frame is up: nothing (the Buwiz gate, first launch, the sign-in screen) stands in front of it. */
  chromeVisible(): boolean;
  toast(message: string, icon: string): void;
  /** A sentence for a failure, from what was thrown. */
  errorText(error: unknown): string;
}

/** A preview the host has a window for. */
interface Owner {
  requestId: string;
  /** The window's id. */
  id: string;
  /** The return it was asked on (null: not on a form page, so no page decides when it ends). */
  identity: string | null;
}

interface NativeOwner {
  generation: number;
  requestId: string;
  /** The return it was asked on (null: not on a form page, so no page decides when it ends). */
  identity: string | null;
}

export function createPreviewHost(deps: HostDeps) {
  /** The preview of each form code, as the Rust side holds it. */
  const owners = new Map<string, Owner>();
  const androidPreviews = new Map<string, NativeOwner>();
  /** The forms whose system print sheet is being prepared or is up (a phone). A lock takes them away. */
  const natives = new Map<string, NativeOwner>();
  let generation = 0;
  let hooked = false;

  /** The preview of `key` is over: the host forgets it and the Rust side deletes its files. */
  function gone(key: string): void {
    const requestId = owners.get(key)?.requestId;
    owners.delete(key);
    deps.previews.remove(key);
    deps.print.closed(key, requestId);
  }

  /** Closes the window of `key` from this side (a lock, leaving the return): the preview is over at once, not when the window says so. */
  function end(key: string): void {
    const owner = owners.get(key);
    if (!owner) return;
    gone(key);
    deps.windows.get(owner.id)?.close();
  }

  /**
   * A request for another return of a form that has a window: the old window closes, and the Rust side keeps the new preview (it
   * already holds the new document; telling it the old window closed would delete it).
   */
  function supersede(key: string): void {
    const owner = owners.get(key);
    if (!owner) return;
    owners.delete(key);
    deps.windows.get(owner.id)?.close();
  }

  /**
   * A phone that previews in the system's print sheet: once the sheet ends, the Rust side forgets the preview. A lock
   * while the PDF is made ends it: the Rust side forgets it (so it refuses to show the sheet), and a sheet that came up anyway is taken down.
   */
  function openNative(event: PrintEvent, show: (key: string, requestId: string) => Promise<void>): void {
    if (!deps.chromeVisible()) {
      deps.print.closed(event.key, event.requestId);
      return;
    }
    endNative();
    const owner = { generation, requestId: event.requestId, identity: formIdentity(deps.route()) };
    natives.set(event.key, owner);
    deps.nativePreviewShown?.(false);
    deps.toast("Preparing the print preview...", "printer");
    const ended = () => owner.generation !== generation || natives.get(event.key) !== owner || !deps.chromeVisible();
    let watch: ReturnType<typeof setInterval> | undefined;
    const stopWatch = () => {
      if (watch !== undefined) clearInterval(watch);
      watch = undefined;
    };
    if (deps.nativeShown) {
      watch = setInterval(() => {
        if (ended()) {
          stopWatch();
          return;
        }
        if (deps.nativeShown!(owner.requestId)) {
          stopWatch();
          deps.nativePreviewShown?.(true);
        }
      }, 100);
    }
    const finish = () => {
      stopWatch();
      if (natives.get(event.key) === owner) deps.nativePreviewShown?.(false);
    };
    show(event.key, owner.requestId).then(
      () => {
        finish();
        if (ended()) return;
        natives.delete(event.key);
        deps.print.closed(event.key, owner.requestId);
      },
      (error: unknown) => {
        finish();
        if (ended()) return;
        natives.delete(event.key);
        deps.print.closed(event.key, owner.requestId);
        deps.toast(`Print preview could not open: ${deps.errorText(error)}`, "triangle-alert");
      },
    );
  }

  /** Every system print sheet ends: the ones being prepared never show, the one up is taken down. */
  function endNative(): void {
    deps.nativePreviewShown?.(false);
    if (!deps.nativePreview || natives.size === 0) return;
    for (const [key, owner] of [...natives]) {
      natives.delete(key);
      deps.print.closed(key, owner.requestId);
    }
    deps.dismissNative?.();
  }

  function open(event: PrintEvent): void {
    if (!deps.available && deps.nativePreview) return openNative(event, deps.nativePreview);
    if (deps.androidPreview) {
      if (!deps.chromeVisible()) {
        deps.print.closed(event.key, event.requestId);
        return;
      }
      // Android passes this string to the system's print UI. Like the desktop
      // window title it is the form and period only: never the return identity,
      // which contains the TIN.
      const title = previewTitle(event.title, deps.period());
      const pending = { generation, requestId: event.requestId, identity: formIdentity(deps.route()) };
      androidPreviews.set(event.key, pending);
      deps.nativePreviewShown?.(false);
      deps.androidPreview(event.key, title, pending.requestId).then(
        () => {
          if (pending.generation === generation && androidPreviews.get(event.key) === pending && deps.chromeVisible()) {
            deps.nativePreviewShown?.(true);
          }
        },
        (error) => {
          if (pending.generation === generation && androidPreviews.get(event.key) === pending) deps.nativePreviewShown?.(false);
          if (pending.generation === generation && androidPreviews.get(event.key) === pending && deps.chromeVisible()) {
            deps.toast(`Print preview could not open: ${deps.errorText(error)}`, "triangle-alert");
          }
        },
      );
      return;
    }
    if (!deps.available) {
      deps.toast(UNAVAILABLE, "printer");
      deps.print.closed(event.key, event.requestId);
      return;
    }
    // Behind a lock nothing shows: no window opens for a request that came while the frame is not up.
    if (!deps.chromeVisible()) {
      deps.print.closed(event.key, event.requestId);
      return;
    }
    const identity = formIdentity(deps.route());
    const id = windowId(event.key, identity);
    if (owners.get(event.key)?.id !== id) supersede(event.key);
    const title = previewTitle(event.title, deps.period());
    deps.previews.apply(event, title);
    const kept = owners.get(event.key);
    const existing = kept ? deps.windows.get(id) : null;
    if (kept && existing) {
      kept.requestId = event.requestId;
      kept.identity = identity;
      existing.set({ title });
      existing.focus();
      return;
    }
    if (!hooked) {
      hooked = true;
      deps.windows.onFirstOpen?.();
    }
    const owner: Owner = { id, identity, requestId: event.requestId };
    owners.set(event.key, owner);
    let win: WindowLike;
    try {
      win = deps.windows.open(id, title, event.key);
    } catch (error) {
      gone(event.key);
      deps.toast(`Print preview could not open: ${deps.errorText(error)}`, "triangle-alert");
      return;
    }
    // Only the window that is this form's preview now may end it.
    win.on("close", () => {
      if (owners.get(event.key) === owner) gone(event.key);
    });
    win.focus();
  }

  return {
    /** What the Rust side says. */
    hear(event: PrintEvent): void {
      if (event.kind !== "unavailable" && deps.print.current && !deps.print.current(event.key, event.requestId)) return;
      if (event.kind === "unavailable") deps.toast(event.message ?? UNAVAILABLE, "printer");
      else if (event.kind === "open") open(event);
      else if (deps.previews.get(event.key)) deps.previews.apply(event);
    },
    /** Every preview ends: a lock, a sign-out, the main window closing. */
    closeAll(): void {
      generation++;
      deps.nativePreviewShown?.(false);
      for (const [key, owner] of androidPreviews) deps.print.closed(key, owner.requestId);
      androidPreviews.clear();
      for (const key of [...owners.keys()]) end(key);
      endNative();
      deps.print.reset?.();
    },
    /** The page on screen is now `here` (a return's identity, or null): the previews of other returns end. */
    leftReturn(here: string | null): void {
      for (const [key, owner] of [...owners]) if (owner.identity !== null && owner.identity !== here) end(key);
      let takeDownNative = false;
      for (const [key, owner] of [...natives]) {
        if (owner.identity === null || owner.identity === here) continue;
        natives.delete(key);
        deps.print.closed(key, owner.requestId);
        takeDownNative = true;
      }
      if (takeDownNative) {
        deps.nativePreviewShown?.(false);
        deps.dismissNative?.();
      }
      for (const [key, owner] of [...androidPreviews]) {
        if (owner.identity === null || owner.identity === here) continue;
        androidPreviews.delete(key);
        deps.print.closed(key, owner.requestId);
        deps.nativePreviewShown?.(false);
      }
    },
    /** For a test: the window id each form code's preview has. */
    windowOf(key: string): string | null {
      return owners.get(key)?.id ?? null;
    },
  };
}
