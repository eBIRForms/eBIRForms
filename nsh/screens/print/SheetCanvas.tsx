// One preview sheet drawn natively: the Rust side's `sheetdoc` parse of the static sheet HTML, painted with a
// canvas instead of a web view (the HTML->NSH spike).
import { Canvas, type CanvasRenderingContext2D, type PressEvent } from "nsh";
import "../../theme/sheet-fonts";
import { focusFromPreview } from "./focusBridge";
import type { SheetFormPage, SheetPaper, SheetRule, SheetText } from "./native";

/** Sheet points (1/72in) to canvas units (1/96in, 1pt = 4/3 units on screen at 100%). */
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
  // Use "px" so CanvasFont does not multiply by 4/3: the canvas's scale already scales sheet points to display units.
  cx.font = `${t.italic ? "italic " : ""}${t.weight} ${t.size}px "${t.family}"`;
  cx.fillStyle = t.color;
  if (t.w > 0 && t.h > 0) {
    // Field value: clipped to its content box, vertically centered
    cx.beginPath();
    cx.rect(t.x, t.y, t.w + (t.align === 2 ? 2 : 0), t.h);
    cx.clip();
    cx.textAlign = t.align === 1 ? "center" : t.align === 2 ? "right" : "left";
    cx.textBaseline = "middle";
    const drawX = t.align === 1 ? t.x + t.w / 2 : t.align === 2 ? t.x + t.w : t.x;
    if (t.letterSpacing && t.letterSpacing !== 0 && t.text.length > 1) {
      const naturalWidth = cx.measureText(t.text).width;
      if (naturalWidth > 0) {
        const targetWidth = Math.max(0, naturalWidth + (t.text.length - 1) * t.letterSpacing);
        const lsScale = targetWidth / naturalWidth;
        cx.translate(drawX, 0);
        cx.scale(lsScale, 1.0);
        cx.translate(-drawX, 0);
      }
    }
    cx.fillText(t.text, drawX, t.midY);
  } else {
    // Caption run: left-aligned at (t.x, baseline). The CSS transform-origin Y is the exact baseline offset.
    cx.textAlign = "left";
    cx.textBaseline = "alphabetic";
    if (t.letterSpacing && t.letterSpacing !== 0 && t.text.length > 1) {
      const naturalWidth = cx.measureText(t.text).width;
      if (naturalWidth > 0) {
        const targetWidth = Math.max(0, naturalWidth + (t.text.length - 1) * t.letterSpacing);
        const lsScale = targetWidth / naturalWidth;
        cx.translate(t.x, 0);
        cx.scale(lsScale, 1.0);
        cx.translate(-t.x, 0);
      }
    }
    cx.fillText(t.text, t.x, t.y + t.origin[1]);
  }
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
  // Scale from sheet points (1/72in) to canvas display units (window points).
  // At 100% zoom, size.width is sheet.width * SHEET_PT (793.7 for A4), so scale = 4/3.
  const scale = size.width / sheet.width;
  cx.scale(scale, scale);
  // The paper stays white whatever the theme (the web view's page did the same).
  cx.fillStyle = "#ffffff";
  cx.fillRect(0, 0, sheet.width, sheet.height);
  for (const page of sheet.pages) drawPage(cx, page);
  cx.restore();
}

function handleCanvasPress(e: PressEvent, sheet: SheetPaper, size: { width: number; height: number }) {
  const scale = size.width / sheet.width;
  if (!scale || scale <= 0) return;
  const ptX = e.position.x / scale;
  const ptY = e.position.y / scale;

  for (const page of sheet.pages) {
    const sx = page.transform[0] || 1;
    const sy = page.transform[3] || 1;
    const tx = page.transform[4] || 0;
    const ty = page.transform[5] || 0;
    const formX = (ptX - tx) / sx;
    const formY = (ptY - ty) / sy;

    for (const f of page.fields) {
      if (formX >= f.x - 4 && formX <= f.x + f.w + 4 && formY >= f.y - 4 && formY <= f.y + f.h + 4) {
        focusFromPreview(f.id);
        return;
      }
    }
  }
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
      onPress={(e) => handleCanvasPress(e, props.sheet(), { width: props.width, height: props.height })}
    />
  );
}
