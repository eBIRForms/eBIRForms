// One preview page drawn natively from bir-sheet `PageOps`: committed sheet data laid out by Rust,
// painted with a canvas instead of a web view or an HTML-derived raster.
import { Canvas, effect, Path2D, platform, signal, token, View, type CanvasRenderingContext2D, type MouseEvent, type PressEvent } from "nsh";
import "../../theme/sheet-fonts";
import { focusPreviewTarget, resolvePreviewCell, type PreviewTarget } from "./focusBridge";
import type { SheetCell, SheetOp, SheetOpsPage } from "./native";

/** Sheet points (1/72in) to canvas units (1/96in, 1pt = 4/3 units on screen at 100%). */
export const SHEET_PT = 4 / 3;

/**
 * The family a canvas is given for one of the sheet's faces. The sheets are set in Arimo and Tinos, which
 * theme/sheet-fonts registers with the app. On Windows the kit's canvas takes its fonts from the system's own
 * collection alone: a registered face is not found there, and the text falls to Segoe UI. So on Windows the canvas
 * is given the installed faces those two are metric-compatible with, Arial and Times New Roman: every run keeps
 * its width and its place (docs/nsh-html-forms.md, Known gaps).
 */
export function canvasFamily(family: string, os: string): string {
  if (os !== "windows") return family;
  if (family === "Arimo") return "Arial";
  if (family === "Tinos") return "Times New Roman";
  return family;
}

const AFFINE = (m: number[]) => [m[0] ?? 0, m[1] ?? 0, m[2] ?? 0, m[3] ?? 0, m[4] ?? 0, m[5] ?? 0] as const;

/**
 * Positions each non-empty word of a caption run with CSS `word-spacing`.
 * Returns `null` when `|wordSpacing| < 0.5pt` (sub-pixel PDF rounding noise,
 * where splitting into separate `fillText` calls would only add integer
 * `measureText` rounding jitter). When splitting is needed, each word's
 * baseline offset is measured from the full prefix `text.slice(0, wordStart)`
 * rather than summing per-word and per-space widths, so rounding never
 * accumulates across words.
 */
export function layoutWordSpacedRuns(
  text: string,
  wordSpacing: number,
  letterSpacing: number,
  measureWidth: (s: string) => number,
): Array<{ word: string; xOffset: number }> | null {
  if (!wordSpacing || Math.abs(wordSpacing) < 0.5 || !text.includes(" ")) return null;
  const words = text.split(" ");
  const out: Array<{ word: string; xOffset: number }> = [];
  let charOffset = 0;
  for (let i = 0; i < words.length; i++) {
    const word = words[i];
    if (word.length > 0) {
      const prefixWidth = charOffset > 0 ? measureWidth(text.slice(0, charOffset)) + charOffset * letterSpacing : 0;
      out.push({ word, xOffset: prefixWidth + i * wordSpacing });
    }
    charOffset += word.length + 1;
  }
  return out;
}

export interface FieldLine {
  text: string;
  y: number;
}

/**
 * Wrap one explicit paragraph `line` to `maxWidth` using `measureWidth`.
 * Breaks on spaces (CSS normal/pre-wrap word boundaries), falling back to
 * character breaks only when a single unbroken token exceeds `maxWidth`.
 */
function wrapLineByWidth(line: string, maxWidth: number, measureWidth: (s: string) => number): string[] {
  if (!line || maxWidth <= 0 || measureWidth(line) <= maxWidth) return [line];
  const out: string[] = [];
  let rest = line;
  while (rest.length > 0) {
    if (measureWidth(rest) <= maxWidth) {
      out.push(rest);
      break;
    }
    // Binary-search the largest prefix length that fits in maxWidth, then step back to the last space.
    let lo = 1;
    let hi = rest.length - 1;
    let lastFit = 1;
    while (lo <= hi) {
      const mid = (lo + hi) >>> 1;
      if (measureWidth(rest.slice(0, mid)) <= maxWidth) {
        lastFit = mid;
        lo = mid + 1;
      } else {
        hi = mid - 1;
      }
    }
    let lastSpace = -1;
    for (let i = lastFit - 1; i >= 0; i--) {
      if (rest[i] === " " || rest[i] === "\t") {
        lastSpace = i;
        break;
      }
    }
    if (lastSpace > 0) {
      out.push(rest.slice(0, lastSpace).replace(/[ \t]+$/, ""));
      rest = rest.slice(lastSpace + 1).replace(/^[ \t]+/, "");
    } else {
      out.push(rest.slice(0, lastFit));
      rest = rest.slice(lastFit);
    }
  }
  return out.length > 0 ? out : [""];
}

/**
 * Lay out a field value into single-line runs so `fillText` never receives a
 * line-break character and Linux, macOS, and Windows draw the same lines,
 * line spacing, and vertical placement.
 *
 * Mirrors `.fi.fs { display: flex; align-items: center; overflow: hidden }`:
 * - Splits on explicit line breaks (`\r\n`, `\r`, `\n`).
 * - When `wrap` is true (CSS `white-space: normal | pre-wrap | pre-line`),
 *   wraps each paragraph to `maxWidth` using `measureWidth`.
 * - Centers the multi-line block vertically around `midY` at `lineHeight`
 *   intervals and drops lines that lie completely outside `[boxY, boxY + boxH]`.
 * - A single-line result returns `[{ text, y: midY }]` unchanged.
 */
export function layoutFieldLines(
  text: string,
  boxY: number,
  boxH: number,
  midY: number,
  maxWidth: number,
  lineHeight: number,
  wrap: boolean,
  measureWidth: (s: string) => number,
): FieldLine[] {
  const paragraphs = text.replace(/\r\n?/g, "\n").split("\n");
  const lines = wrap && maxWidth > 0 ? paragraphs.flatMap((p) => wrapLineByWidth(p, maxWidth, measureWidth)) : paragraphs;
  if (lines.length === 1) {
    return [{ text: lines[0], y: midY }];
  }
  const lh = lineHeight > 0 ? lineHeight : boxH / lines.length;
  const half = (lines.length - 1) / 2;
  const out: FieldLine[] = [];
  for (let i = 0; i < lines.length; i++) {
    const y = midY + (i - half) * lh;
    if (boxH > 0 && (y + lh / 2 <= boxY || y - lh / 2 >= boxY + boxH)) continue;
    out.push({ text: lines[i], y });
  }
  return out;
}


function drawRuleOp(cx: CanvasRenderingContext2D, op: SheetOp) {
  if (op.kind === "image") {
    if (op.href) cx.drawImage(op.href, op.x, op.y, op.w, op.h);
    return;
  }
  if (op.kind === "path") {
    const path = new Path2D(op.path);
    if (op.fill && op.fill !== "none") {
      cx.fillStyle = op.fill;
      cx.fill(path, op.fillRule === "evenodd" ? "evenodd" : "nonzero");
    }
    if (op.stroke && op.stroke !== "none") {
      cx.strokeStyle = op.stroke;
      cx.lineWidth = op.strokeWidth || 1;
      cx.stroke(path);
    }
    return;
  }
  if (op.fill && op.fill !== "none") {
    cx.fillStyle = op.fill;
    cx.fillRect(op.x, op.y, op.w, op.h);
  }
  if (op.stroke && op.stroke !== "none") {
    cx.strokeStyle = op.stroke;
    cx.lineWidth = op.strokeWidth || 1;
    cx.strokeRect(op.x, op.y, op.w, op.h);
  }
}

function drawSpacedText(cx: CanvasRenderingContext2D, text: string, x: number, y: number, letterSpacing: number, wordSpacing: number) {
  const runs = layoutWordSpacedRuns(text, wordSpacing, letterSpacing, (s) => cx.measureText(s).width);
  const drawOne = (part: string, at: number) => {
    if (letterSpacing !== 0 && part.length > 1) {
      const naturalWidth = cx.measureText(part).width;
      if (naturalWidth > 0) {
        const targetWidth = Math.max(0, naturalWidth + (part.length - 1) * letterSpacing);
        cx.save();
        cx.translate(at, 0);
        cx.scale(targetWidth / naturalWidth, 1.0);
        cx.translate(-at, 0);
        cx.fillText(part, at, y);
        cx.restore();
        return;
      }
    }
    cx.fillText(part, at, y);
  };
  if (runs === null) {
    drawOne(text, x);
    return;
  }
  for (const run of runs) drawOne(run.word, x + run.xOffset);
}

/** Explicit and width-wrapped lines of a baseline-anchored run, starting at `anchorY`. */
function layoutBaselineLines(
  text: string,
  anchorY: number,
  maxWidth: number,
  lineHeight: number,
  wrap: boolean,
  measureWidth: (s: string) => number,
): FieldLine[] {
  const paragraphs = text.replace(/\r\n?/g, "\n").split("\n");
  const lines = wrap && maxWidth > 0 ? paragraphs.flatMap((p) => wrapLineByWidth(p, maxWidth, measureWidth)) : paragraphs;
  const lh = lineHeight > 0 ? lineHeight : 0;
  return lines.map((line, index) => ({ text: line, y: anchorY + index * lh }));
}

function drawTextOp(cx: CanvasRenderingContext2D, op: SheetOp) {
  // Use "px" so CanvasFont does not multiply by 4/3: the canvas's scale already scales sheet points to display units.
  cx.font = `${op.italic ? "italic " : ""}${op.weight} ${op.size}px "${canvasFamily(op.face, platform.os)}"`;
  cx.fillStyle = op.colour;
  cx.textAlign = op.align === 1 ? "center" : op.align === 2 ? "right" : "left";
  // `x` is the horizontal anchor the contract names; the box's left edge is recovered from it.
  // `boxY` is carried separately because a baseline-anchored boxed run can still need clipping.
  const boxX = op.align === 1 ? op.x - op.w / 2 : op.align === 2 ? op.x - op.w : op.x;
  if (op.clip && op.w > 0 && op.h > 0) {
    cx.beginPath();
    cx.rect(boxX, op.boxY, op.w, op.h);
    cx.clip();
  }
  const lineHeight = op.lineHeight || op.size * 1.2;
  if (op.anchor === 1) {
    // A middle-anchored field line: canvas's own middle baseline is the contract's anchor.
    cx.textBaseline = "middle";
    // Vertical dropping is clipping too: an unclipped run keeps every overflow line.
    const lines = layoutFieldLines(op.text, op.boxY, op.clip ? op.h : 0, op.anchorY, op.w, lineHeight, op.wrap, (s) => cx.measureText(s).width);
    for (const line of lines) {
      if (line.text) drawSpacedText(cx, line.text, op.x, line.y, op.letterSpacing || 0, 0);
    }
    return;
  }
  // Alphabetic baseline: captions and any explicitly baseline-anchored box text.
  cx.textBaseline = "alphabetic";
  const lines = layoutBaselineLines(op.text, op.anchorY, op.wrap ? op.w : 0, lineHeight, op.wrap, (s) => cx.measureText(s).width);
  for (let index = 0; index < lines.length; index++) {
    const line = lines[index];
    if (!line.text) continue;
    let wordSpacing = op.wordSpacing || 0;
    if (op.align === 3 && op.w > 0 && index + 1 < lines.length) {
      const spaces = line.text.split(" ").length - 1;
      if (spaces > 0) {
        const letter = op.letterSpacing || 0;
        const natural = cx.measureText(line.text).width + Math.max(0, line.text.length - 1) * letter + spaces * wordSpacing;
        wordSpacing += Math.max(0, (op.w - natural) / spaces);
      }
    }
    drawSpacedText(cx, line.text, op.x, line.y, op.letterSpacing || 0, wordSpacing);
  }
}

function drawOp(cx: CanvasRenderingContext2D, op: SheetOp) {
  cx.save();
  const [a, b, c, d, e, f] = AFFINE(op.matrix);
  cx.transform(a, b, c, d, e, f);
  if (op.kind === "text") drawTextOp(cx, op);
  else drawRuleOp(cx, op);
  cx.restore();
}

function drawPage(cx: CanvasRenderingContext2D, page: SheetOpsPage, size: { width: number; height: number }, paper: string) {
  cx.save();
  // Scale from paper points (1/72in) to canvas display units (window points).
  const scale = size.width / page.width;
  cx.scale(scale, scale);
  cx.fillStyle = paper;
  cx.fillRect(0, 0, page.width, page.height);
  for (const op of page.ops) drawOp(cx, op);
  cx.restore();
}

/** One rectangle of the hover overlay, in the canvas's display units (window points). */
export interface HoverRect {
  key: string;
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The field under the pointer: its target on the form page and the rectangles it lights up. */
export interface HoveredHighlight {
  groupId: string;
  target: PreviewTarget;
  rects: HoverRect[];
}

/** The cell of `page` under the paper point, or null: the smallest box wins where cells overlap. */
function hitCell(page: SheetOpsPage, paperX: number, paperY: number, previewKey: string): { cell: SheetCell; target: PreviewTarget } | null {
  let best: { cell: SheetCell; target: PreviewTarget; area: number } | null = null;
  for (const cell of page.cells ?? []) {
    if (!cell.writerKey) continue;
    if (paperX < cell.x - 2 || paperX > cell.x + cell.w + 2 || paperY < cell.y - 2 || paperY > cell.y + cell.h + 2) continue;
    const target = resolvePreviewCell(previewKey, cell.id, cell.writerKey);
    if (!target) continue;
    const area = cell.w * cell.h;
    if (!best || area < best.area) best = { cell, target, area };
  }
  return best;
}

/** What the pointer at `pos` (canvas display units) hovers on `page`, or null: nothing mapped, or no cell. */
export function computeHit(
  pos: { x: number; y: number },
  page: SheetOpsPage,
  size: { width: number; height: number },
  previewKey: string,
): HoveredHighlight | null {
  const scale = size.width / page.width;
  if (!scale || scale <= 0) return null;
  const paperX = pos.x / scale;
  const paperY = pos.y / scale;
  const hit = hitCell(page, paperX, paperY, previewKey);
  if (!hit) return null;
  const toDisplay = (c: SheetCell): HoverRect => ({ key: c.id, x: c.x * scale, y: c.y * scale, w: c.w * scale, h: c.h * scale });
  const target = hit.target;
  if (target.mode === "single") return { groupId: target.groupId, target, rects: [toDisplay(hit.cell)] };
  const group = (page.cells ?? []).filter((cell) => resolvePreviewCell(previewKey, cell.id, cell.writerKey)?.groupId === target.groupId);
  const cells = group.length > 0 ? group : [hit.cell];
  if (target.mode === "multi") {
    return { groupId: target.groupId, target, rects: cells.map((c, idx) => ({ ...toDisplay(c), key: `${c.id}-${idx}` })) };
  }
  const rects = cells.map((c) => toDisplay(c));
  const minX = Math.min(...rects.map((r) => r.x));
  const minY = Math.min(...rects.map((r) => r.y));
  const maxX = Math.max(...rects.map((r) => r.x + r.w));
  const maxY = Math.max(...rects.map((r) => r.y + r.h));
  return { groupId: target.groupId, target, rects: [{ key: `${target.groupId}-union`, x: minX, y: minY, w: maxX - minX, h: maxY - minY }] };
}

/**
 * A printed page of the preview as a canvas. `page` is the row's accessor (it re-reads when the document changes);
 * `width`/`height` are the shown size in window points. `interactive` (the desktop's Field links toggle) turns on
 * the hover bounding boxes and the click-to-focus.
 */
export function SheetCanvas(props: {
  page: () => SheetOpsPage;
  width: number;
  height: number;
  testID?: string;
  previewKey?: string;
  interactive?: () => boolean;
}) {
  const hovered = signal<HoveredHighlight | null>(null);
  effect(() => {
    if (!props.interactive?.() && hovered() !== null) hovered.set(null);
  });
  const hitAt = (pos: { x: number; y: number }): HoveredHighlight | null => {
    if (!props.interactive?.() || !props.previewKey) return null;
    return computeHit(pos, props.page(), { width: props.width, height: props.height }, props.previewKey);
  };
  const move = (e: MouseEvent) => {
    if (!props.interactive?.()) {
      if (hovered() !== null) hovered.set(null);
      return;
    }
    const hit = hitAt(e.position);
    if ((hit?.groupId ?? null) !== (hovered()?.groupId ?? null)) hovered.set(hit);
  };
  const press = (e: PressEvent) => {
    if (!props.interactive?.() || !props.previewKey) return;
    const hit = hitAt(e.position);
    if (hit) focusPreviewTarget(props.previewKey, hit.target);
  };
  return (
    <View style={{ position: "relative", width: props.width, height: props.height }}>
      <Canvas
        testID={props.testID}
        class="bg-paper shadow-md"
        style={{ width: props.width, height: props.height }}
        draw={(cx, size) => drawPage(cx, props.page(), size, token("paper"))}
        onMouseMove={move}
        onMouseLeave={() => hovered.set(null)}
        onPress={press}
      />
      <If when={hovered() !== null}>
        <View style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0, pointerEvents: "none" }}>
          <Each of={hovered()?.rects ?? []} key={(r) => r.key}>
            {(r) => (
              <View
                testID="print-hover-box"
                class="rounded-[3px] border-2 border-accent-blue bg-accent-blue/15"
                style={{ position: "absolute", left: r().x, top: r().y, width: r().w, height: r().h, pointerEvents: "none" }}
              />
            )}
          </Each>
        </View>
      </If>
    </View>
  );
}
