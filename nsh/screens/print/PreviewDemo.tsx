// A test fixture, not a screen: the preview window's content (PreviewWindow) in the main window, over a made-up preview of
// the demo form, with buttons that only record what they were asked (the real ones make a PDF and open a panel).
// `open(entry, { host: { params } })`: `mode` "ok" (default), "fail" (every button fails), "cancel" (Save as PDF is cancelled)
// or "hang" (Save as PDF never answers, as a panel that never opens).
// The recorded calls are the text under the window (testID pd-log).
import { host, mount, signal, Text, View } from "nsh";
import "../../theme/fonts";
import "../../theme/sheet-fonts";
import type { PrintActions, SheetDocument } from "./native";
import { PreviewWindow } from "./PreviewWindow";
import { registerFormBridge } from "./focusBridge";
import { previews } from "./store";

const calls = signal<string[]>([]);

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
          rules: [{ image: false, x: 40, y: 40, w: 200, h: 2, fill: "#000000", href: "", matrix: [1, 0, 0, 1, 0, 0] }],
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
            },
          ],
        },
      ],
    },
  ],
};

const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms));

function Demo() {
  const mode = ((host.params ?? {}) as { mode?: string }).mode ?? "ok";
  // The preview's click-to-focus, wired as the form page wires it: the bridge lives in the app's own engine
  // (a test file's module state never crosses into it), and the focuses are logged with the button calls.
  registerFormBridge({
    formCode: "2551Q",
    resolveCell: (_cellId, writerKey) => (writerKey === "demoField" ? { groupId: "key:demoField", mode: "multi", rowId: "0:0" } : null),
    focusTarget: (target) => {
      calls.update((all) => [...all, `focus ${target.rowId}`]);
      return true;
    },
  });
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
    ...(mode === "webview" ? {} : { sheetDoc: async () => SHEET_DOC }),
  };
  return (
    <View class="flex-1">
      <PreviewWindow previewKey="2551Q" actions={actions} />
      <Text testID="pd-log">{`calls: ${calls().join(", ") || "none"}`}</Text>
    </View>
  );
}

mount(Demo);
