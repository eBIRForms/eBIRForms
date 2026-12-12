// A test fixture, not a screen: the preview window's content (PreviewWindow) in the main window, over a made-up preview of
// the demo form, with buttons that only record what they were asked (the real ones make a PDF and open a panel).
// `open(entry, { host: { params } })`: `mode` "ok" (default), "fail" (every button fails), "cancel" (Save as PDF is cancelled)
// or "hang" (Save as PDF never answers, as a panel that never opens). What shows the sheet has its own modes:
//   "pictures"   the real actions of Windows and Linux: the pictures exist next to the document for the canvases
//   "other"      the same, for a form the canvases do not draw (its document has no sheets): the pictures show it
//   "other-web"  that form where there are no pictures (macOS): the web view shows its page
//   "no-doc"     the document for the canvases fails: the web view shows the page
//   "webview"    no document for the canvases at all: the web view shows the page
//   "words"      the canvases' form whose document, from its second revision on, holds words they cannot draw (a receipt
//                page, the test-send strip): it comes with no sheets, and the web view takes the preview over from the
//                document as it is then (pd-asked: "page")
//   "words-pictures"  the same where the pictures exist (Windows, Linux): the pictures take it over
// The recorded calls are the text under the window (testID pd-log); under it, what the window asked of the Rust side
// for the sheet (pd-asked: "doc", "sheets"), the page loads it counted (pd-loads), and `Test: a newer document`, which
// brings the preview's next revision as an edit of the form does.
import { cleanup, host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import "../../theme/fonts";
import "../../theme/sheet-fonts";
import type { PrintActions, SheetDocument, SheetImage } from "./native";
import { PreviewWindow } from "./PreviewWindow";
import { registerFormBridge } from "./focusBridge";
import { previews } from "./store";

const calls = signal<string[]>([]);
/** What the window asked of the Rust side for the sheet, in order: "doc" (the document for the canvases), "sheets" (the pictures). */
const asked = signal<string[]>([]);

/** The smallest document the canvas path draws: one A4 sheet, one page, a rule, a caption and a field value. */
const SHEET_DOC: SheetDocument = {
  form: "2551Q",
  sheets: [
    {
      label: "Page 1 of 1",
      flow: false,
      width: 595.28,
      height: 841.89,
      pages: [
        {
          transform: [0.8781, 0, 0, 0.8781, 28.9, -114.1],
          cells: [{ id: "p1c50", writerKey: "demoField", x: 0, y: 0, w: 612, h: 936 }],
          rules: [{ image: false, x: 40, y: 40, w: 200, h: 2, fill: "#000000", href: "", path: "", stroke: "", strokeWidth: 0, fillRule: "", matrix: [1, 0, 0, 1, 0, 0] }],
          texts: [
            {
              id: "p1t0",
              text: "BIR Form 2551Q",
              x: 40,
              y: 60,
              w: 0,
              h: 0,
              family: "Arimo",
              size: 12,
              weight: 700,
              italic: false,
              color: "#000000",
              align: 0,
              midY: 68,
              origin: [0, 6],
              transform: [1, 0, 0, 1, 0, 0],
              letterSpacing: 0,
              wordSpacing: 0,
              lineHeight: 0,
              wrap: false,
            },
          ],
          fields: [
            {
              id: "p1f0",
              text: "JUANA S. SANTOS",
              x: 40,
              y: 100,
              w: 200,
              h: 12,
              family: "Arimo",
              size: 8,
              weight: 400,
              italic: false,
              color: "#000000",
              align: 0,
              midY: 106,
              origin: [100, 6],
              transform: [1, 0, 0, 1, 0, 0],
              letterSpacing: 0,
              wordSpacing: 0,
              lineHeight: 0,
              wrap: false,
            },
          ],
        },
      ],
    },
  ],
};

/** The document of a form the canvases do not draw: its form, and no sheets. */
const OTHER_DOC: SheetDocument = { form: "1701Q", sheets: [] };

/** A document of the canvases' form that they cannot draw whole: no sheets either. */
const WORDS_DOC: SheetDocument = { form: "2551Q", sheets: [] };

/** One sheet as a picture (a 1 x 1 PNG stands in for the page the Rust side draws). */
const PICTURE: SheetImage = {
  src: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==",
  width: 794,
  height: 1123,
};

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

function Demo() {
  const mode = ((host.params ?? {}) as { mode?: string }).mode ?? "ok";
  // The preview's click-to-focus, wired as the form page wires it: the bridge lives in the app's own engine
  // (a test file's module state never crosses into it), and the focuses are logged with the button calls.
  cleanup(
    registerFormBridge({
      formCode: "2551Q",
      resolveCell: (_cellId, writerKey) => (writerKey === "demoField" ? { groupId: "key:demoField", mode: "multi", rowId: "0:0" } : null),
      focusTarget: (target) => {
        calls.update((all) => [...all, `focus ${target.rowId}`]);
        return true;
      },
    }),
  );
  previews.apply({
    kind: "open",
    key: "2551Q",
    requestId: "preview-demo-1",
    title: "BIR Form 2551Q · Q1 2026",
    url: "",
    html: "",
    script: "",
    revision: 1,
    pages: 4,
    paper: "A4",
    paperWidth: 595.28,
    sheet: "Folio",
    zoom: 0.8782,
    message: null,
  });
  const actions: PrintActions = {
    async print(key) {
      calls.update((all) => [...all, `print ${key}`]);
      await wait(250);
      if (mode === "fail") throw new Error("No printer is available.");
    },
    async savePdf(key) {
      calls.update((all) => [...all, `save ${key}`]);
      if (mode === "hang") return new Promise<string | null>(() => {});
      await wait(250);
      if (mode === "fail") throw new Error("Could not save the PDF: the disk is full.");
      return mode === "cancel" ? null : "/Users/<name>/Documents/BIR Form 2551Q.pdf";
    },
    stoppedWaiting(what) {
      calls.update((all) => [...all, `stopped ${what}`]);
    },
    // `mode: "webview"` leaves the canvas path out, so the web-view branch stays covered.
    ...(mode === "webview"
      ? {}
      : {
          async sheetDoc() {
            asked.update((all) => [...all, "doc"]);
            if (mode === "no-doc") throw new Error("The preview is closed.");
            if (mode === "other" || mode === "other-web") return OTHER_DOC;
            const revised = (previews.get("2551Q")?.revision ?? 1) > 1;
            return (mode === "words" || mode === "words-pictures") && revised ? WORDS_DOC : SHEET_DOC;
          },
          sheetPage() {
            asked.update((all) => [...all, "page"]);
            return '<html><body><div class="sheet"></div></body></html>';
          },
        }),
    ...(mode === "pictures" || mode === "other" || mode === "words-pictures"
      ? {
          async sheets() {
            asked.update((all) => [...all, "sheets"]);
            return [PICTURE];
          },
        }
      : {}),
  };
  /** The preview's next revision, as an edit of the form brings it. */
  const revise = () => {
    const now = previews.get("2551Q");
    if (!now) return;
    previews.apply({
      kind: "update",
      key: now.key,
      requestId: "preview-demo-1",
      title: now.title,
      url: now.url,
      html: "",
      script: "",
      revision: now.revision + 1,
      pages: now.pages,
      paper: now.paper,
      paperWidth: now.paperWidth,
      sheet: now.sheet,
      zoom: now.zoom,
      message: null,
    });
  };
  return (
    <View class="flex-1">
      <PreviewWindow previewKey="2551Q" actions={actions} />
      <Text testID="pd-log">{`calls: ${calls().join(", ") || "none"}`}</Text>
      <Text testID="pd-asked">{`asked: ${asked().join(", ") || "nothing"}`}</Text>
      <Text testID="pd-loads">{`page loads: ${previews.get("2551Q")?.loads ?? 0}`}</Text>
      <Text testID="pd-revision">{`revision: ${previews.get("2551Q")?.revision ?? 0}`}</Text>
      <Button testID="pd-revise" onPress={revise}>
        <Text>Test: a newer document</Text>
      </Button>
    </View>
  );
}

mount(Demo);
