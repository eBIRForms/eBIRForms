// The print preview window's content (track D3): a toolbar over the filled sheet. Opened by host.tsx in a second window
// (no sidebar, no frame chrome); the toolbar follows the theme, the sheet stays white (the page is the Rust side's static
// HTML, shown inline: a `file:` page is never granted to a web view where capabilities are enforced). Nothing here prints: Print and Save as PDF
// ask the Rust side (native.ts), which makes one PDF from the same document for both.
import { cleanup, colorScheme, effect, Image, keymap, platform, Scroll, signal, token, View, WebView, type WebViewRef } from "nsh";
import { currentWindow } from "nsh/desktop";
import { errorText } from "../../lib/errors";
import { AppButton, IconButton, Line, Popover, Switch, Text } from "../../ui";
import { printFlush, type PrintActions, REAL_ACTIONS, type SheetDocument, type SheetImage } from "./native";
import { SHEET_PT, SheetCanvas } from "./SheetCanvas";
import { previews } from "./store";
import { baseName, chromeScript, pageSummary } from "./titles";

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

/** The window of the preview of `previewKey` (a form code). `actions` are the buttons' work: a test passes its own. */
export function PreviewWindow(props: { previewKey: string; actions?: PrintActions }) {
  let web!: WebViewRef;
  const info = () => previews.get(props.previewKey);
  const loaded = signal(false);
  const width = signal(0);
  // The zoom: null is Fit width, a number the percent (the buttons and the keys step it by 5).
  const zoomPct = signal<number | null>(null);
  const busy = signal<"" | "print" | "save">("");
  const note = signal<Note | null>(null);
  // The form guide (desktop only, OFF by default): hovering the preview draws the field's bounding
  // boxes, clicking scrolls the form page to it with a fading highlight.
  const formGuide = signal(false);
  const interactive = () => platform.desktop && formGuide();
  // Where the app draws natively the sheets are canvases (sheetDoc: the HTML->NSH spike, every platform);
  // where only pictures exist they are images in a scroll view; elsewhere a web view shows the sheet's page.
  const actions = props.actions ?? REAL_ACTIONS;
  const draw = actions.sheets;
  const drawDoc = actions.sheetDoc;
  // The canvas is proven for BIR Form 2551Q only: every other form keeps the web view
  // until its own port lands (docs/nsh-forms, one form at a time). The document says
  // the form: main keys previews per return ("draft-1"), not per form.
  const native = () => drawDoc !== undefined && doc()?.form === "2551Q";
  const sheets = signal<SheetImage[]>([]);
  const doc = signal<SheetDocument | null>(null);
  let asked = 0;
  let askedDoc = 0;
  let drawnRevision = -1;
  let docRevision = -1;

  // The document parsed for the canvases, asked again at every revision like the pictures.
  effect(() => {
    const revision = info()?.revision;
    if (!drawDoc || revision === undefined || revision === docRevision) return;
    docRevision = revision;
    const mine = ++askedDoc;
    void drawDoc(props.previewKey)
      .then((parsed) => {
        if (mine !== askedDoc) return;
        const first = doc() === null;
        doc.set(parsed);
        if (first) {
          previews.noteLoad(props.previewKey);
          // The marker is the canvas's only where the canvas draws: on the web-view
          // path the view's own onLoad raises it when the page really shows.
          if (parsed.form === "2551Q") loaded.set(true);
        }
      })
      .catch((error) => {
        if (mine === askedDoc) note.set({ tone: "danger", text: `The sheet did not load: ${errorText(error)}` });
      });
  });

  // The pictures of the newest document: asked again at every revision (the Rust side draws only the sheets that changed).
  // An answer that a newer question overtook is dropped.
  effect(() => {
    const revision = info()?.revision;
    // Once per revision: the store changes for other reasons too (the load count below).
    if (!draw || revision === undefined || revision === drawnRevision) return;
    drawnRevision = revision;
    const mine = ++asked;
    void draw(props.previewKey)
      .then((drawn) => {
        if (mine !== asked) return;
        const first = sheets().length === 0;
        sheets.set(drawn);
        if (first) {
          previews.noteLoad(props.previewKey);
          loaded.set(true);
        }
      })
      .catch((error) => {
        if (mine === asked) note.set({ tone: "danger", text: `The sheet did not load: ${errorText(error)}` });
      });
  });

  /** The width Fit width gives a sheet, in window points: the window's width less the desk, never over twice the sheet. */
  const fitWidth = (sheetW: number) => Math.max(120, Math.min(width() - 2 * DESK_PAD, sheetW * 2));
  /** The zoom percent the first sheet shows at now, for the step buttons' start: the explicit one, or Fit width's. */
  const currentPct = () => {
    const pct = zoomPct();
    if (pct !== null) return pct;
    const first = doc()?.sheets[0];
    const pic = sheets()[0];
    const sheetW = first ? first.width * SHEET_PT : pic?.width;
    if (!sheetW || width() <= 0) return 100;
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

  // The Rust side sends a script for every change of the document: the page is never reloaded, so it keeps its scroll.
  // The newest script is also run when the page finishes loading (a change may have come while it loaded).
  effect(() => {
    const script = info()?.script;
    if (!native() && !draw && loaded() && script) web.injectJavaScript(script);
  });

  // The desk and the size of the sheets: again when the theme, the choice or the window's width changes.
  effect(() => {
    const pct = zoomPct();
    const desk = token("selected");
    const dark = colorScheme() === "dark";
    width();
    if (!native() && !draw && loaded()) web.injectJavaScript(chromeScript(pct === null ? "fit" : pct / 100, desk, dark));
  });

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
    note.set(null);
    try {
      // The document the Rust side prints is only as fresh as the last sync: a keystroke still inside the form's
      // debounce would print the old values. Flush and sync the live form sessions first — synchronous, a no-op
      // when nothing is staged.
      printFlush.run?.();
      if (kind === "print") {
        await actions.print(key);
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
  if (platform.desktop) {
    const win = currentWindow();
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
        <If when={platform.desktop && native()}>
          <Text variant="meta" tone="fg2">Form guide</Text>
          <Switch testID="print-form-guide" label="Form guide" checked={formGuide()} onChange={(on) => formGuide.set(on)} />
        </If>
        <Popover
          testID="print-info-pop"
          width={230}
          trigger={<IconButton testID="print-info" icon="info" tooltip="About this preview" keepsFocus />}
        >
          <Text variant="metaStrong" testID="print-info-summary">{summary()}</Text>
          <Text variant="meta" tone="fg2">{`Showing at ${currentPct()}%`}</Text>
          <If when={platform.desktop}>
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
      <View class="flex-1" onLayout={(e) => width.set(Math.round(e.bounds.size.width))}>
        <If when={loaded()}>
          <View testID="print-sheet-loaded" style={{ width: 0, height: 0 }} />
        </If>
        <If when={native()}>
          <Scroll testID="print-sheet" class="min-h-0 flex-1 bg-selected" contentClass="items-center" contentStyle={{ padding: DESK_PAD, gap: DESK_PAD }}>
            <Each of={(doc()?.sheets ?? []).map((sheet, at) => ({ ...sheet, page: at + 1 }))} key={(sheet) => sheet.page}>
              {(sheet) => (
                <SheetCanvas
                  testID={`print-sheet-${sheet().page}`}
                  sheet={sheet}
                  width={shownSheet(sheet()).width}
                  height={shownSheet(sheet()).height}
                  previewKey={props.previewKey}
                  interactive={interactive}
                />
              )}
            </Each>
          </Scroll>
        </If>
        <If when={!native() && draw !== undefined}>
          <Scroll testID="print-sheet" class="min-h-0 flex-1 bg-selected" contentClass="items-center" contentStyle={{ padding: DESK_PAD, gap: DESK_PAD }}>
            <Each of={sheets().map((sheet, at) => ({ ...sheet, page: at + 1 }))} key={(sheet) => sheet.page}>
              {(sheet) => (
                <Image
                  testID={`print-sheet-${sheet().page}`}
                  src={sheet().src}
                  style={{ ...shown(sheet()), backgroundColor: "#ffffff", boxShadow: "0 2px 10px rgba(0,0,0,0.25)" }}
                />
              )}
            </Each>
          </Scroll>
        </If>
        <If when={!native() && draw === undefined}>
        <WebView
          ref={web}
          testID="print-sheet"
          html={info()?.html ?? ""}
          scrollable
          style={{ flex: 1 }}
          onLoadStart={() => loaded.set(false)}
          onLoad={() => {
            previews.noteLoad(props.previewKey);
            loaded.set(true);
          }}
          onError={(e) => note.set({ tone: "danger", text: `The sheet did not load: ${e.message}` })}
        />
        </If>
      </View>
    </View>
  );
}
