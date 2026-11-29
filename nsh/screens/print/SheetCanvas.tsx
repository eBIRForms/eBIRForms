// One preview sheet drawn natively: the Rust side's `sheetdoc` parse of the static sheet HTML, painted with a
// canvas instead of a web view (the HTML->NSH spike). Sheet points are CSS points (1/72in); canvas units are
// NSH points (1/96in, what `font-size: Npt` parses to), so the whole sheet scales by 4/3 once.
import { Canvas, type CanvasRenderingContext2D } from "nsh";
import type { SheetFormPage, SheetPaper, SheetRule, SheetText } from "./native";

/** Sheet points (1/72in) to canvas units (1/96in, what `Npt` parses to). */
export const SHEET_PT = 4 / 3;

const AFFINE = (m: number[]) => [m[0] ?? 0, m[1] ?? 0, m[2] ?? 0, m[3] ?? 0, m[4] ?? 0, m[5] ?? 0] as const;

function drawRule(cx: CanvasRenderingContext2D, rule: SheetRule) {
  cx.save();
  const [a, b, c, d, e, f] = AFFINE(rule.matrix);
  cx.transform(a, b, c, d, e, f);
  if (rule.image) {
    if (rule.href) cx.drawImage(rule.href, rule.x, rule.y, rule.w, rule.h);
  } else if (rule.fill && rule.fill !== "none") {
    cx.fillStyle = rule.fill;
    cx.fillRect(rule.x, rule.y, rule.w, rule.h);
  }
  cx.restore();
}

function drawText(cx: CanvasRenderingContext2D, t: SheetText) {
  cx.save();
  // CSS transform-origin is relative to the run's box top-left: move there, apply, come back.
  const ox = t.x + t.origin[0];
  const oy = t.y + t.origin[1];
  cx.translate(ox, oy);
  const [a, b, c, d, e, f] = AFFINE(t.transform);
  cx.transform(a, b, c, d, e, f);
  cx.translate(-ox, -oy);
  cx.font = `${t.italic ? "italic " : ""}${t.weight} ${t.size}pt "${t.family}"`;
  cx.fillStyle = t.color;
  cx.textAlign = t.align === 1 ? "center" : t.align === 2 ? "right" : "left";
  cx.textBaseline = "middle";
  // A field's value is clipped to its content box (the frozen CSS's overflow), a caption has no box.
  if (t.w > 0 && t.h > 0) {
    cx.beginPath();
    cx.rect(t.x, t.y, t.w, t.h);
    cx.clip();
  }
  cx.fillText(t.text, t.x, t.midY);
  cx.restore();
}

function drawPage(cx: CanvasRenderingContext2D, page: SheetFormPage) {
  cx.save();
  const [a, b, c, d, e, f] = AFFINE(page.transform);
  cx.transform(a, b, c, d, e, f);
  // The frozen order: rule layer, then captions, then the field values over them.
  for (const rule of page.rules) drawRule(cx, rule);
  for (const text of page.texts) drawText(cx, text);
  for (const text of page.fields) drawText(cx, text);
  cx.restore();
}

function drawSheet(cx: CanvasRenderingContext2D, sheet: SheetPaper, size: { width: number; height: number }) {
  cx.save();
  cx.scale(size.width / (sheet.width * SHEET_PT), size.height / (sheet.height * SHEET_PT));
  // The paper stays white whatever the theme (the web view's page did the same).
  cx.fillStyle = "#ffffff";
  cx.fillRect(0, 0, sheet.width, sheet.height);
  for (const page of sheet.pages) drawPage(cx, page);
  cx.restore();
}

/**
 * A sheet of the preview as a canvas. `sheet` is the row's accessor (it re-reads when the document changes);
 * `width`/`height` are the shown size in window points, as `PreviewWindow.shown` computes for the pictures.
 */
export function SheetCanvas(props: { sheet: () => SheetPaper; width: number; height: number; testID?: string }) {
  return (
    <Canvas
      testID={props.testID}
      style={{
        width: props.width,
        height: props.height,
        backgroundColor: "#ffffff",
        boxShadow: "0 2px 10px rgba(0,0,0,0.25)",
      }}
      draw={(cx, size) => drawSheet(cx, props.sheet(), size)}
    />
  );
}
