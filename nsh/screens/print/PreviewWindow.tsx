// The print preview window's content (track D3): a toolbar over the filled sheet. Opened by host.tsx in a second window
// (no sidebar, no frame chrome); the toolbar follows the theme, the sheet stays white (the page is the Rust side's static
// HTML, shown inline: a `file:` page is never granted to a web view where capabilities are enforced). Nothing here prints: Print and Save as PDF
// ask the Rust side (native.ts), which makes one PDF from the same document for both.
import { colorScheme, effect, Image, Scroll, signal, token, View, WebView, type WebViewRef } from "nsh";
import { errorText } from "../../lib/errors";
import { AppButton, Line, Segmented, Spinner } from "../../ui";
import { printFlush, type PrintActions, REAL_ACTIONS, type SheetDocument, type SheetImage } from "./native";
import { SHEET_PT, SheetCanvas } from "./SheetCanvas";
import { previews } from "./store";
import { baseName, chromeScript, pageSummary, type ZoomMode } from "./titles";

/** The desk around the sheets, in points. */
const DESK_PAD = 16;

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
  const zoom = signal<ZoomMode>("fit");
  const busy = signal<"" | "print" | "save">("");
  const note = signal<Note | null>(null);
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

  /** A sheet's size on screen, in window points: pictures arrive in points, canvases' sheet points are x4/3 first. */
  const shown = (sheet: { width: number; height: number }) => {
    const fit = Math.max(120, Math.min(width() - 2 * DESK_PAD, sheet.width * 2));
    const w = zoom() === "fit" && width() > 0 ? fit : sheet.width;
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
    const mode = zoom();
    const desk = token("selected");
    const dark = colorScheme() === "dark";
    width();
    if (!native() && !draw && loaded()) web.injectJavaScript(chromeScript(mode, desk, dark));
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

  return (
    <View testID="print-window" class="flex-1 bg-background">
      <View class="h-12 shrink-0 flex-row items-center gap-3 border-b border-border bg-card px-3">
        <View>
          <Segmented
            testID="print-zoom"
            label="Zoom"
            value={zoom()}
            onChange={(value) => zoom.set(value as ZoomMode)}
            options={[
              { value: "fit", label: "Fit width" },
              { value: "100", label: "100%" },
            ]}
          />
        </View>
        <View class="min-w-0 flex-1 flex-row items-center gap-2">
          <Line testID="print-summary" variant="meta" tone="fg2">
            {summary()}
          </Line>
          <If when={busy() !== ""}>
            <Spinner size={14} label="Preparing the PDF" />
          </If>
          <Line testID="print-note" variant="meta" tone={note()?.tone ?? "fg2"}>
            {busy() !== "" ? "Preparing the PDF…" : (note()?.text ?? "")}
          </Line>
          <If when={busy() !== ""}>
            <AppButton testID="print-stop-waiting" label="Cancel" variant="ghost" size="sm" onPress={stopWaiting} />
          </If>
        </View>
        <AppButton testID="print-save-pdf" label="Save as PDF" icon="save" disabled={busy() !== ""} onPress={() => void run("save")} />
        <AppButton testID="print-print" label="Print" icon="printer" variant="primary" disabled={busy() !== ""} onPress={() => void run("print")} />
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
