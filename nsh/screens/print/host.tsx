// The print preview's host (track D3): imported once by App.tsx, it listens to the Rust side (src/print.rs) and opens ONE
// preview window per return in a second window (nsh/desktop). The window's content is PreviewWindow.tsx; what it shows comes from
// store.ts; what the host decides (which window, when one ends) is controller.ts. Nothing here draws.
//
//   a sheet was asked for     -> open the window, or focus the one open for that return (its title and sheet refreshed in place)
//   a newer document          -> the store gets its revision; the window asks for the new PageOps and redraws
//   no window on this device  -> iOS: the system print sheet shows the PDF (Print.previewsNatively); Android: the system print
//                                preview (Print.nativePreview); elsewhere a toast says so
//
// A preview belongs to the return it was opened on: leaving that form, or opening another return, closes the window, and so does closing
// the main window. So do a lock, a log out, a sign-out (the session changes), a switch to another taxpayer, and whatever else takes the frame away (the Buwiz gate, the
// sign-in screen): a preview shows a taxpayer's TIN and amounts, and Print and Save as PDF still work in it. The user closing the window
// tells the Rust side, which forgets the preview.
import { effect, untracked } from "nsh";
import { displays, isAvailable, Window } from "nsh/desktop";
import { doorStatus } from "../../bir";
import { errorText } from "../../lib/errors";
import { dropNativePrintPreviewReturn, nativePrintPreviewReported, nativePrintPreviewShown, onReleaseKeptSystemPrintUi, onSystemPrintUiLifecycle, type SystemPrintUiAnswer, systemPrintUiKeptByThisLock } from "../../lib/nativePrintPreview";
import { frequencyOf, type Frequency, periodLabel } from "../../lib/periods";
import { app, store, toast } from "../../shell";
import type { FormTarget } from "../form/FormPage";
import { createPreviewHost } from "./controller";
import { hasNativePreview, Print } from "./native";
import { PreviewWindow } from "./PreviewWindow";
import { testPreviewSize } from "./size";
import { previews } from "./store";
import { formIdentity } from "./titles";

export { UNAVAILABLE } from "./titles";

/** The key of the preview whose phone print sheet is up, else null (nsh/lib/nativePrintPreview.ts). iOS's sheet is UIKit's, outside the semantic tree; this signal backs the test-only markers in App.tsx and Android's return lock. */
export { nativePrintPreviewShown };

/** The period of the return on screen, as the sidebar says it ("Q1 2026"); null for a Form library sample or no form page. */
function periodNow(): string | null {
  const route = untracked(() => app.route());
  const target = route.view === "form" ? (route.params.target as FormTarget | undefined) : undefined;
  if (!target || target.mode === "sample") return null;
  const index = untracked(() => store.screenIndex()) as { c: string; freq: Frequency }[];
  return periodLabel(frequencyOf(index, target.formCode), target.year, target.period, true);
}

/** A window that fits the display: the sheet is 794 wide, a page of it about 1100 tall. A test environment may instead name one exact capture size. */
function startSize(): { width: number; height: number } {
  const test = testPreviewSize(process.env.BIR_PRINT_PREVIEW_SIZE, doorStatus().testEnvironment);
  if (test) return test;
  const area = untracked(() => displays())[0]?.visibleBounds;
  return { width: 940, height: Math.max(520, Math.min(1100, area ? area.size.height - 60 : 900)) };
}

const host = createPreviewHost({
  // Android previews in the system's print UI, never in a second window.
  available: isAvailable && !hasNativePreview,
  nativePreviewShown: (key: string | null) => nativePrintPreviewReported(key),
  windows: {
    get: (id) => Window.get(id),
    open: (id, title, key) =>
      Window.open(() => <PreviewWindow previewKey={key} />, {
        id,
        kind: "normal",
        title,
        defaultSize: startSize(),
        minSize: { width: 560, height: 420 },
      }),
    // Quitting closes every window (Application.quit); the main window really closing (no tray to hide it to) must take the previews
    // with it, or they would keep the app alive.
    onFirstOpen: () => void Window.get("main")?.on("close", () => host.closeAll()),
  },
  ...(Print.previewsNatively()
    ? {
        nativePreview: (key: string, requestId: string) => Print.printRequest(key, requestId),
        dismissNative: () => Print.dismissNative(),
        nativeShown: (requestId: string) => Print.nativeShown(requestId),
      }
    : hasNativePreview
      ? {
          // Android's system print preview: settles when the print framework finishes with it. Closing the request
          // (Print.closedRequest) cancels a preview that is still up, so there is no separate dismiss.
          nativePreview: (key: string, requestId: string) => Print.openNative(key, requestId),
          nativeShown: (requestId: string) => Print.nativeShown(requestId),
        }
      : {}),
  print: {
    closed: (key, requestId) => requestId ? Print.closedRequest(key, requestId) : Print.closed(key),
    current: (key, requestId) => Print.current(key, requestId),
    reset: () => Print.reset(),
    keptThroughLock: (key, requestId) => Print.keptThroughLock(key, requestId),
    resetKeepingNative: () => Print.resetKeepingNative(),
  },
  previews,
  route: () => untracked(() => app.route()),
  period: periodNow,
  chromeVisible: () => untracked(() => app.chromeVisible()),
  toast: (message, icon) => void toast(message, icon),
  errorText,
});

Print.listen(host.hear);

// Leaving the return a preview was asked on ends it.
effect(() => {
  const here = formIdentity(app.route());
  untracked(() => host.leftReturn(here));
});

// Nothing of a taxpayer stays up behind a lock: the frame going away (the account gate, the sign-in screen, a lock or a log out) ends every
// preview, and so does any change of session (another taxpayer signing in, the account gate opening again). The frame going away also
// drops the print preview's return token, so no later lifecycle edge skips the lock. Android's background lock that keeps the system
// print UI for the print framework (the host answered "kept", see Print.lifecycleNative): every close that lock causes (its session
// reset, the frame, the taxpayer) asks systemPrintUiKeptByThisLock. The frame coming back (unlocked) disposes a kept preview the
// framework is done with.
const closeAll = () => host.closeAll({ keepSystemPrintUi: systemPrintUiKeptByThisLock() });
// Android's print host hears every lifecycle change (Shell asks it before a background lock, see lifecycleKeepsSystemPrintUi).
onSystemPrintUiLifecycle((now) => Print.lifecycleNative(now) as SystemPrintUiAnswer);
effect(() => {
  if (!app.chromeVisible())
    untracked(() => {
      dropNativePrintPreviewReturn();
      closeAll();
    });
  else untracked(() => Print.sweepKeptNative());
});
onReleaseKeptSystemPrintUi(() => Print.releaseKeptNative());
app.onSessionChange(closeAll);

// A preview shows one taxpayer's TIN and amounts, so switching the frame to another taxpayer ends every preview, the one being prepared too
// (help desk: the return on screen can stay while the frame is on someone else).
let shownRoot = untracked(() => app.taxpayer()?.tin_root ?? null);
effect(() => {
  const root = app.taxpayer()?.tin_root ?? null;
  untracked(() => {
    if (root === shownRoot) return;
    shownRoot = root;
    closeAll();
  });
});
