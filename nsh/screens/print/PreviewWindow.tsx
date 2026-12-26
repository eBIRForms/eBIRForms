// The print preview window's content (track D3): a toolbar over the filled sheet. Opened by host.tsx in a second window
// (no sidebar, no frame chrome); the toolbar follows the theme, the sheet stays white (drawn on native SheetCanvas from
// bir-sheet's committed PageOps). Nothing here prints: Print and Save as PDF ask the Rust side (native.ts), which
// renders from the same PrintState for both.
import { cleanup, effect, keymap, pixelRatio, platform, Scroll, signal, untracked, View, type ScrollRef } from "nsh";
import { currentWindow } from "nsh/desktop";
import { errorText } from "../../lib/errors";
import { AppButton, IconButton, Line, Popover, Switch, Text } from "../../ui";
import { printFlush, type PrintActions, REAL_ACTIONS, type SheetOpsDocument } from "./native";
import { guideFocusFor } from "./focusBridge";
import { SHEET_PT, SheetCanvas, focusFromPress, guidedRects, sheetOpsProblem, windowScale } from "./SheetCanvas";
import { previews } from "./store";
import { baseName, pageSummary } from "./titles";

/** The desk around the sheets, in points. */
const DESK_PAD = 16;
/** The zoom percent's ends and step (the buttons and the keys zoom by 5%). */
const ZOOM_MIN = 10;
const ZOOM_MAX = 400;
const ZOOM_STEP = 5;

/** What the toolbar last said about a button's work. */
interface Note {
  tone: "fg2" | "danger";
  text: string;
}

/** The window of the preview of `previewKey` (the key of a return's preview). `actions` are the buttons' work: a test passes its own. */
export function PreviewWindow(props: { previewKey: string; actions?: PrintActions }) {
  const info = () => previews.get(props.previewKey);
  const loaded = signal(false);
  const loadedRevision = signal(0);
  const width = signal(0);
  const height = signal(0);
  const scrollY = signal(0);
  // The zoom: null is Fit width, a number the percent (the buttons and the keys step it by 5).
  const zoomPct = signal<number | null>(null);
  const busy = signal<"" | "print" | "save">("");
  const printPanelUp = signal(false);
  const note = signal<Note | null>(null);
  // The form guide (desktop only, OFF by default): hovering the preview draws the field's bounding
  // boxes, clicking scrolls the form page to it with a fading highlight.
  const formGuide = signal(false);
  const interactive = () => (false as boolean) && formGuide();
  // macOS, Linux, Android and Windows draw the committed sheet from PageOps.
  // While a canvas answer is pending nothing is mounted, so no fallback renderer
  // starts only to be replaced.
  // The window handle is captured while this component renders: after an await it cannot be asked again.
  const win = currentWindow();
  // The preview window's own screen scale: page canvases redraw when it changes, not on every move or resize.
  const scale = windowScale(() => win.state(), pixelRatio);
  const windowId = win.id;
  const actions = props.actions ?? REAL_ACTIONS;
  const drawOps = actions.sheetOps;
  const opsDoc = signal<SheetOpsDocument | null>(null);
  let askedDoc = 0;
  let docRevision = -1;

  // Committed-sheet document: asked when the window opens and again at every revision.
  effect(() => {
    const revision = info()?.revision;
    if (!drawOps || revision === undefined || revision === docRevision) return;
    docRevision = revision;
    note.set(null);
    printPanelUp.set(false);
    const mine = ++askedDoc;
    void drawOps(props.previewKey)
      .then((parsed) => {
        if (mine !== askedDoc) return;
        const problem = sheetOpsProblem(parsed);
        if (problem) throw new Error(problem);
        const first = opsDoc() === null;
        opsDoc.set(parsed);
        loadedRevision.set(revision);
        if (first) {
          previews.noteLoad(props.previewKey);
          loaded.set(true);
        }
      })
      .catch((error) => {
        if (mine !== askedDoc) return;
        opsDoc.set(null);
        note.set({ tone: "danger", text: `The sheet did not load: ${errorText(error)}` });
      });
  });

  /** The width Fit width gives a sheet, in window points: the window's width less the desk, never over twice the sheet. */
  const fitWidth = (sheetW: number) => Math.max(120, Math.min(width() - 2 * DESK_PAD, sheetW * 2));
  /** The zoom percent the first sheet shows at now, for the step buttons' start: the explicit one, or Fit width's. */
  const currentPct = () => {
    const pct = zoomPct();
    if (pct !== null) return pct;
    if (width() <= 0) return 100;
    const firstOps = opsDoc()?.pages[0];
    const sheetW = firstOps ? firstOps.width * SHEET_PT : undefined;
    if (!sheetW) return 100;
    return Math.round((fitWidth(sheetW) / sheetW) * 100);
  };
  /** A 5% step up or down from what shows now: off a fit percent it lands on the next 5 over or under. */
  const stepZoom = (dir: 1 | -1) => {
    const cur = currentPct();
    const next =
      dir === 1
        ? Math.min(ZOOM_MAX, Math.floor(cur / ZOOM_STEP + 0.01) * ZOOM_STEP + ZOOM_STEP)
        : Math.max(ZOOM_MIN, Math.ceil(cur / ZOOM_STEP - 0.01) * ZOOM_STEP - ZOOM_STEP);
    zoomPct.set(next);
  };

  /** A sheet's size on screen, in window points: pictures arrive in points, canvases' sheet points are x4/3 first. */
  const shown = (sheet: { width: number; height: number }) => {
    const pct = zoomPct();
    const w = pct !== null ? (sheet.width * pct) / 100 : fitWidth(sheet.width);
    return { width: w, height: (w * sheet.height) / sheet.width };
  };
  /** A parsed sheet's shown size: its points are sheet points, the canvas's are window points. */
  const shownSheet = (sheet: { width: number; height: number }) => shown({ width: sheet.width * SHEET_PT, height: sheet.height * SHEET_PT });

  // Form guide, page to preview: a field focused on the form page brings its first printed box into view (once per
  // focus; a zoom or a new revision of the sheet does not move the view again). A focus a click on this preview caused
  // leaves the view where the click was.
  let scroller: ScrollRef | undefined;
  let guidedSeq = -1;
  effect(() => {
    const focus = interactive() ? guideFocusFor(props.previewKey) : null;
    const doc = opsDoc();
    if (!focus || !doc || focus.seq === guidedSeq || !height()) return;
    guidedSeq = focus.seq;
    untracked(() => {
      if (focusFromPress(props.previewKey, focus)) return;
      let top = DESK_PAD;
      for (const page of doc.pages) {
        const size = shownSheet(page);
        const first = guidedRects(page, size, props.previewKey)[0];
        if (first) {
          const inView = first.y + top >= scrollY() && first.y + first.h + top <= scrollY() + height();
          if (!inView) scroller?.scrollTo({ y: Math.max(0, top + first.y - height() / 3), animated: true });
          return;
        }
        top += size.height + DESK_PAD;
      }
    });
  });

  /** Whether half or more of a page is inside the scroll viewport. The semantic markers let the e2e proof
   * distinguish the page on screen from the later pages that are always mounted in the scroll content. */
  const visiblePage = (pageNumber: number) => {
    const pages = opsDoc()?.pages ?? [];
    const viewport = height();
    if (!viewport) return false;
    let top = DESK_PAD;
    for (const [index, page] of pages.entries()) {
      const pageHeight = shownSheet(page).height;
      const bottom = top + pageHeight;
      if (index + 1 === pageNumber) {
        const overlap = Math.min(bottom, scrollY() + viewport) - Math.max(top, scrollY());
        return overlap >= pageHeight * 0.5;
      }
      top = bottom + DESK_PAD;
    }
    return false;
  };

  const summary = () => {
    const now = info();
    return now ? pageSummary(now) : "";
  };

  // Each press is a ticket; Cancel takes a new one, so a press's answer that comes after its Cancel is dropped.
  let ticket = 0;
  const run = async (kind: "print" | "save") => {
    const key = props.previewKey;
    if (busy() !== "" || !info()) return;
    const actions = props.actions ?? REAL_ACTIONS;
    const mine = ++ticket;
    busy.set(kind);
    if (kind === "print") printPanelUp.set(false);
    note.set(null);
    try {
      // The document the Rust side prints is only as fresh as the last sync: a keystroke still inside the form's
      // debounce would print the old values. Flush and sync the live form sessions first — synchronous, a no-op
      // when nothing is staged.
      printFlush.run?.();
      if (kind === "print") {
        let poll: ReturnType<typeof setInterval> | null = null;
        if (actions.panelShown) {
          poll = setInterval(() => {
            if (mine !== ticket) {
              if (poll !== null) clearInterval(poll);
              poll = null;
              return;
            }
            if (actions.panelShown?.(windowId)) {
              printPanelUp.set(true);
              if (poll !== null) clearInterval(poll);
              poll = null;
            }
          }, 100);
        }
        try {
          const printed = await actions.print(key, windowId);
          if (mine === ticket && printed === false) {
            printPanelUp.set(false);
            note.set({ tone: "fg2", text: "Print cancelled." });
          } else if (mine === ticket) {
            printPanelUp.set(actions.panelShown ? actions.panelShown(windowId) : true);
          }
        } finally {
          if (poll !== null) clearInterval(poll);
        }
      } else {
        const path = await actions.savePdf(key);
        if (mine === ticket && path) note.set({ tone: "fg2", text: `Saved ${baseName(path)}` });
      }
    } catch (error) {
      if (mine === ticket) note.set({ tone: "danger", text: errorText(error) });
    } finally {
      if (mine === ticket) busy.set("");
    }
  };

  // The way out of a wait that never ends (a panel that never answers): it always works, the buttons work again, and the
  // app's log says it was used.
  const stopWaiting = () => {
    const kind = busy();
    if (kind === "") return;
    ticket++;
    busy.set("");
    note.set({ tone: "fg2", text: "Stopped waiting. Press the button again to try once more." });
    (props.actions ?? REAL_ACTIONS).stoppedWaiting?.(kind === "print" ? "Print" : "Save as PDF");
  };

  // The keys (desktop, only while this window has the keyboard focus): the bindings come and go with the focus,
  // so a key pressed in another window is never taken here.
  if ((false as boolean)) {
    let unbind: (() => void) | null = null;
    const applyFocus = (focused: boolean) => {
      if (focused && !unbind) {
        unbind = keymap.bind({
          "mod+minus": () => stepZoom(-1),
          "mod+plus": () => stepZoom(1),
          "mod+0": () => zoomPct.set(100),
          "mod+shift+0": () => zoomPct.set(null),
          "mod+p": () => void run("print"),
          "mod+s": () => void run("save"),
        });
      } else if (!focused && unbind) {
        unbind();
        unbind = null;
      }
    };
    applyFocus(win.state()?.focused ?? true);
    const off = win.on("focusChange", (e) => applyFocus(e.focused));
    cleanup(() => {
      off();
      unbind?.();
    });
  }

  const shortcutLines: [string, string][] = [
    ["Zoom in", keymap.label("mod+plus")],
    ["Zoom out", keymap.label("mod+minus")],
    ["100%", keymap.label("mod+0")],
    ["Fit width", keymap.label("mod+shift+0")],
    ["Print", keymap.label("mod+p")],
    ["Save as PDF", keymap.label("mod+s")],
  ];

  return (
    <View testID="print-window" class="flex-1 bg-background">
      <If when={(false as boolean)}>
        <View testID={`print-window-identity:${windowId}`} accessibilityElementsHidden class="absolute top-0 left-0" style={{ width: 1, height: 1, opacity: 0, pointerEvents: "none" }} />
      </If>
      <View class="h-12 shrink-0 flex-row items-center gap-1.5 border-b border-border bg-card px-3">
        <AppButton testID="print-zoom-100" label="100%" variant="secondary" size="sm" onPress={() => zoomPct.set(100)} />
        <IconButton
          testID="print-zoom-fit"
          icon="unfold-horizontal"
          tooltip="Fit width"
          shortcut={keymap.label("mod+shift+0")}
          pressed={zoomPct() === null}
          onPress={() => zoomPct.set(null)}
        />
        <IconButton testID="print-zoom-out" icon="zoom-out" tooltip="Zoom out" shortcut={keymap.label("mod+minus")} onPress={() => stepZoom(-1)} />
        <IconButton testID="print-zoom-in" icon="zoom-in" tooltip="Zoom in" shortcut={keymap.label("mod+plus")} onPress={() => stepZoom(1)} />
        <View class="min-w-0 flex-1 flex-row items-center gap-2 pl-2">
          <Line testID="print-note" variant="meta" tone={note()?.tone ?? "fg2"}>
            {note()?.text ?? ""}
          </Line>
          <If when={busy() !== ""}>
            <AppButton testID="print-stop-waiting" label="Cancel" variant="ghost" size="sm" onPress={stopWaiting} />
          </If>
        </View>
        <If when={(false as boolean) && opsDoc() !== null}>
          <Text variant="meta" tone="fg2">Form guide</Text>
          <Switch testID="print-form-guide" label="Form guide" checked={formGuide()} onChange={(on) => formGuide.set(on)} />
        </If>
        <Popover
          testID="print-info-pop"
          width={230}
          trigger={<IconButton testID="print-info" icon="info" tooltip="About this preview" keepsFocus />}
        >
          <Text variant="metaStrong" testID="print-info-summary">{summary()}</Text>
          <Text testID="print-info-zoom" variant="meta" tone="fg2">{`Showing at ${currentPct()}%`}</Text>
          <If when={(false as boolean)}>
            <View class="gap-1 pt-1">
              <Each of={shortcutLines} key={(line) => line[0]}>
                {(line) => (
                  <View class="flex-row items-center justify-between gap-4">
                    <Text variant="meta" tone="fg2">{line()[0]}</Text>
                    <Text variant="meta" tone="fg3">{line()[1]}</Text>
                  </View>
                )}
              </Each>
            </View>
          </If>
        </Popover>
        <IconButton
          testID="print-save-pdf"
          icon="save"
          tooltip="Save as PDF"
          shortcut={keymap.label("mod+s")}
          loading={busy() === "save"}
          disabled={busy() !== ""}
          onPress={() => void run("save")}
        />
        <IconButton
          testID="print-print"
          icon="printer"
          tooltip="Print"
          shortcut={keymap.label("mod+p")}
          loading={busy() === "print"}
          disabled={busy() !== ""}
          onPress={() => void run("print")}
        />
      </View>
      <View class="flex-1 bg-selected" onLayout={(e) => { width.set(Math.round(e.bounds.size.width)); height.set(Math.round(e.bounds.size.height)); }}>
        <If when={loaded()}>
          <View testID="print-sheet-loaded" class="absolute top-0 left-0" style={{ width: 1, height: 1, opacity: 0, pointerEvents: "none" }} />
        </If>
        <If when={printPanelUp()}>
          <View testID="print-panel-up" class="absolute top-0 left-0" style={{ width: 1, height: 1, opacity: 0, pointerEvents: "none" }} />
        </If>
        <If when={loadedRevision() > 0 && loadedRevision() === info()?.revision}>
          <View testID={`print-doc-revision-${loadedRevision()}`} class="absolute top-0 left-0" style={{ width: 1, height: 1, opacity: 0, pointerEvents: "none" }} />
        </If>
        <If when={opsDoc() !== null}>
          <Scroll ref={(r: ScrollRef) => (scroller = r)} testID="print-sheet" class="min-h-0 flex-1 bg-selected" contentClass="items-center" contentStyle={{ padding: DESK_PAD, gap: DESK_PAD }} onScroll={(e) => scrollY.set(e.offset.y)}>
            <Each of={(opsDoc()?.pages ?? []).map((page, at) => ({ ...page, page: at + 1 }))} key={(page) => page.page}>
              {(page) => (
                <View class="relative">
                  <If when={visiblePage(page().page)}>
                    <View
                      testID={`print-sheet-${page().page}-visible`}
                      class="absolute left-0"
                      style={{
                        top: Math.floor(shownSheet(page()).height / 2),
                        width: 1,
                        height: 1,
                        opacity: 0,
                        pointerEvents: "none",
                      }}
                    />
                  </If>
                  <SheetCanvas
                    testID={`print-sheet-${page().page}`}
                    page={page}
                    width={shownSheet(page()).width}
                    height={shownSheet(page()).height}
                    previewKey={props.previewKey}
                    interactive={interactive}
                    pixelRatio={scale}
                  />
                </View>
              )}
            </Each>
          </Scroll>
        </If>
      </View>
    </View>
  );
}
