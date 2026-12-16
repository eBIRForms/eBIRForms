// A test fixture, not a screen: the preview window's content (PreviewWindow) in the main window, over a made-up
// preview of the demo form, with buttons that only record what they were asked (the real ones make a PDF and open
// a panel). `open(entry, { host: { params } })`: `mode` "ok" (default), "fail" (every button fails), "cancel"
// (Save as PDF is cancelled), "cancel-print" (the system print panel is cancelled), "hang" (Save as PDF never answers), "no-doc" (the PageOps call fails) or
// "fail-revision" (the first PageOps call answers and a revision fails). The recorded
// calls are the text under the window (testID pd-log); under it, the window's PageOps questions (pd-asked), the
// counted loads (pd-loads), and `Test: a newer document`, which brings the preview's next revision as an edit does.
import { cleanup, host, mount, signal, Text, View } from "nsh";
import { Button } from "nsh/base";
import "../../theme/fonts";
import "../../theme/sheet-fonts";
import type { PrintActions, SheetDocument, SheetOpsDocument } from "./native";
import { PreviewWindow } from "./PreviewWindow";
import { registerFormBridge } from "./focusBridge";
import { previews } from "./store";

const calls = signal<string[]>([]);
/** What the window asked of the Rust side for the sheet, in order: "ops" (the committed sheet's PageOps). */
const asked = signal<string[]>([]);

/** The smallest document the canvas path draws: one A4 page, a rule, a caption and a field value. */
const SHEET_DOC: SheetOpsDocument = {
  form: "2551Q",
  pages: [
    {
      label: "Page 1 of 1",
      width: 595.28,
      height: 841.89,
      cells: [{ id: "p1c50", writerKey: "demoField", x: 0, y: 0, w: 612, h: 936 }],
      ops: [
        {
          kind: "rect",
          x: 40,
          y: 40,
          w: 200,
          h: 2,
          fill: "#000000",
          stroke: "",
          strokeWidth: 0,
          fillRule: "",
          href: "",
          path: "",
          matrix: [1, 0, 0, 1, 0, 0],
          face: "",
          size: 0,
          weight: 400,
          italic: false,
          boxX: 0,
          boxY: 0,
          anchorY: 0,
          anchor: 0,
          align: 0,
          letterSpacing: 0,
          wordSpacing: 0,
          lineHeight: 0,
          wrap: false,
          clip: false,
          colour: "",
          text: "",
        },
        {
          kind: "text",
          x: 40,
          y: 0,
          w: 0,
          h: 0,
          fill: "",
          stroke: "",
          strokeWidth: 0,
          fillRule: "",
          href: "",
          path: "",
          matrix: [1, 0, 0, 1, 0, 0],
          face: "Arimo",
          size: 12,
          weight: 700,
          italic: false,
          boxX: 0,
          boxY: 0,
          anchorY: 68,
          anchor: 0,
          align: 0,
          letterSpacing: 0,
          wordSpacing: 0,
          lineHeight: 0,
          wrap: false,
          clip: false,
          colour: "#000000",
          text: "BIR Form 2551Q",
        },
        {
          kind: "text",
          x: 40,
          y: 0,
          w: 200,
          h: 12,
          fill: "",
          stroke: "",
          strokeWidth: 0,
          fillRule: "",
          href: "",
          path: "",
          matrix: [1, 0, 0, 1, 0, 0],
          face: "Arimo",
          size: 8,
          weight: 400,
          italic: false,
          boxX: 40,
          boxY: 100,
          anchorY: 106,
          anchor: 1,
          align: 0,
          letterSpacing: 0,
          wordSpacing: 0,
          lineHeight: 0,
          wrap: false,
          clip: true,
          colour: "#000000",
          text: "JUANA S. SANTOS",
        },
      ],
    },
  ],
};

/** The same one-page sheet in the legacy parser-oracle shape macOS and Windows still use. */
const LEGACY_DOC: SheetDocument = {
  form: "2551Q",
  sheets: [
    {
      label: "Page 1 of 1",
      flow: false,
      width: 595.28,
      height: 841.89,
      pages: [
        {
          transform: [1, 0, 0, 1, 0, 0],
          rules: [],
          texts: [],
          fields: [
            {
              id: "p1c50",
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
          cells: [{ id: "p1c50", writerKey: "demoField", x: 0, y: 0, w: 612, h: 936 }],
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
    renderKey: "print-state-v1:demo-1",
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
      return mode !== "cancel-print";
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
    async sheetOps() {
      const before = asked().length;
      asked.update((all) => [...all, "ops"]);
      if (mode === "no-doc" || (mode === "fail-revision" && before > 0)) throw new Error("The preview is closed.");
      return SHEET_DOC;
    },
    async sheetDoc() {
      asked.update((all) => [...all, "doc"]);
      return LEGACY_DOC;
    },
    sheetPage() {
      return "<html><body><div class=\"sheet\">Demo sheet</div></body></html>";
    },
    sheetScript() {
      return "";
    },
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
      renderKey: `print-state-v1:demo-${now.revision + 1}`,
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
