// One preview page drawn natively from bir-sheet `PageOps`: committed sheet data laid out by Rust,
// painted with a canvas instead of a web view or an HTML-derived raster.
import { Canvas, effect, Path2D, platform, signal, token, View, type CanvasRenderingContext2D, type MouseEvent, type PressEvent } from "nsh";
import "../../theme/sheet-fonts";
import { focusPreviewTarget, guideFocusFor, guidesCell, resolvePreviewCell, type PreviewTarget } from "./focusBridge";
import { sheetGlyphAdvance } from "./sheet-font-metrics";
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

const TEXT_ALIGN_CENTER = 1;
const TEXT_ALIGN_RIGHT = 2;
const TEXT_ALIGN_JUSTIFY = 3;

const AFFINE = (m: number[]) => [m[0] ?? 0, m[1] ?? 0, m[2] ?? 0, m[3] ?? 0, m[4] ?? 0, m[5] ?? 0] as const;

/**
 * The width of one single-line run exactly as the PDF painter's `spaced_width` computes it:
 * the advance of each character's glyph, letter spacing after every character but the last,
 * and word spacing after each whitespace character. The measure callback is the canvas's own
 * one-glyph measurement; there is no glyph scaling and no word-by-word approximation.
 */
export function spacedTextWidth(
  text: string,
  letterSpacing: number,
  wordSpacing: number,
  measureWidth: (s: string) => number,
): number {
  const chars = Array.from(text);
  let width = 0;
  for (let index = 0; index < chars.length; index++) {
    const ch = chars[index];
    width += measureWidth(ch);
    if (/\s/u.test(ch)) width += wordSpacing;
    if (index + 1 < chars.length) width += letterSpacing;
  }
  return width;
}

export interface FieldLine {
  text: string;
  y: number;
  /** True on the last visual line of an explicit paragraph: justification stops there. */
  paragraphEnd: boolean;
}

/**
 * Wrap one explicit paragraph `line` to `maxWidth` using `measureWidth`.
 * Breaks on spaces (CSS normal/pre-wrap word boundaries), falling back to
 * character breaks only when a single unbroken token exceeds `maxWidth`.
 */
export function wrapLineByWidth(line: string, maxWidth: number, measureWidth: (s: string) => number): string[] {
  if (!line || maxWidth <= 0 || measureWidth(line) <= maxWidth) return [line];
  const out: string[] = [];
  let rest = line;
  while (rest.length > 0) {
    if (measureWidth(rest) <= maxWidth) {
      out.push(rest);
      break;
    }
    // Binary-search the largest Unicode-scalar prefix that fits, then step back to whitespace.
    const chars = Array.from(rest);
    let lo = 1;
    let hi = chars.length - 1;
    let lastFit = 1;
    while (lo <= hi) {
      const mid = (lo + hi) >>> 1;
      if (measureWidth(chars.slice(0, mid).join("")) <= maxWidth) {
        lastFit = mid;
        lo = mid + 1;
      } else {
        hi = mid - 1;
      }
    }
    let lastSpace = -1;
    for (let i = lastFit - 1; i >= 0; i--) {
      if (chars[i] === " " || chars[i] === "\t") {
        lastSpace = i;
        break;
      }
    }
    if (lastSpace > 0) {
      out.push(chars.slice(0, lastSpace).join("").replace(/[ \t]+$/, ""));
      rest = chars.slice(lastSpace + 1).join("").replace(/^[ \t]+/, "");
    } else {
      out.push(chars.slice(0, lastFit).join(""));
      rest = chars.slice(lastFit).join("");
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
  const lines: { text: string; paragraphEnd: boolean }[] = [];
  for (const paragraph of paragraphs) {
    const visual = wrap && maxWidth > 0 ? wrapLineByWidth(paragraph, maxWidth, measureWidth) : [paragraph];
    for (let index = 0; index < visual.length; index++) {
      lines.push({ text: visual[index], paragraphEnd: index + 1 === visual.length });
    }
  }
  if (lines.length === 1) {
    return [{ text: lines[0].text, y: midY, paragraphEnd: lines[0].paragraphEnd }];
  }
  const lh = lineHeight > 0 ? lineHeight : boxH / lines.length;
  const half = (lines.length - 1) / 2;
  const out: FieldLine[] = [];
  for (let i = 0; i < lines.length; i++) {
    const y = midY + (i - half) * lh;
    if (boxH > 0 && (y + lh / 2 <= boxY || y - lh / 2 >= boxY + boxH)) continue;
    out.push({ text: lines[i].text, y, paragraphEnd: lines[i].paragraphEnd });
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
      cx.lineWidth = op.strokeWidth === 0 ? 0.01 : op.strokeWidth ?? 1;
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
    cx.lineWidth = op.strokeWidth === 0 ? 0.01 : op.strokeWidth ?? 1;
    cx.strokeRect(op.x, op.y, op.w, op.h);
  }
}

function drawSpacedText(
  cx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  letterSpacing: number,
  wordSpacing: number,
  align: number,
  measureWidth: (s: string) => number,
) {
  const width = spacedTextWidth(text, letterSpacing, wordSpacing, measureWidth);
  let cursor = align === TEXT_ALIGN_CENTER ? x - width / 2 : align === TEXT_ALIGN_RIGHT ? x - width : x;
  cx.textAlign = "left";
  const chars = Array.from(text);
  for (let index = 0; index < chars.length; index++) {
    const ch = chars[index];
    cx.fillText(ch, cursor, y);
    cursor += measureWidth(ch);
    if (/\s/u.test(ch)) cursor += wordSpacing;
    if (index + 1 < chars.length) cursor += letterSpacing;
  }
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
  const lines: { text: string; paragraphEnd: boolean }[] = [];
  for (const paragraph of paragraphs) {
    const visual = wrap && maxWidth > 0 ? wrapLineByWidth(paragraph, maxWidth, measureWidth) : [paragraph];
    for (let index = 0; index < visual.length; index++) {
      lines.push({ text: visual[index], paragraphEnd: index + 1 === visual.length });
    }
  }
  const lh = lineHeight > 0 ? lineHeight : 0;
  return lines.map((line, index) => ({ text: line.text, y: anchorY + index * lh, paragraphEnd: line.paragraphEnd }));
}

function drawJustifiedLine(cx: CanvasRenderingContext2D, line: FieldLine, op: SheetOp, letterSpacing: number, y: number, measureWidth: (s: string) => number) {
  let wordSpacing = op.wordSpacing || 0;
  if (op.align === TEXT_ALIGN_JUSTIFY && op.w > 0 && !line.paragraphEnd) {
    const spaces = Array.from(line.text).filter((ch) => /\s/u.test(ch)).length;
    if (spaces > 0) {
      const natural = spacedTextWidth(line.text, letterSpacing, wordSpacing, measureWidth);
      wordSpacing += Math.max(0, (op.w - natural) / spaces);
    }
  }
  drawSpacedText(cx, line.text, op.x, y, letterSpacing, wordSpacing, op.align, measureWidth);
}


function drawTextOp(cx: CanvasRenderingContext2D, op: SheetOp) {
  // Use "px" so CanvasFont does not multiply by 4/3: the canvas's scale already scales sheet points to display units.
  cx.font = `${op.italic ? "italic " : ""}${op.weight} ${op.size}px "${canvasFamily(op.face, platform.os)}"`;
  cx.fillStyle = op.colour;
  // `x` is the horizontal alignment anchor; `boxX`/`boxY` are the clip box's own untransformed origin.
  if (op.clip && op.w > 0 && op.h > 0) {
    cx.beginPath();
    cx.rect(op.boxX, op.boxY, op.w, op.h);
    cx.clip();
  }
  const lineHeight = op.lineHeight || op.size * 1.2;
  const letterSpacing = op.letterSpacing || 0;
  const wordSpacing = op.wordSpacing || 0;
  const glyphWidth = (one: string) => sheetGlyphAdvance(op.face ?? "", op.weight || 400, op.italic === true, one, op.size) ?? cx.measureText(one).width;
  const measure = (part: string) => spacedTextWidth(part, letterSpacing, wordSpacing, glyphWidth);
  if (op.anchor === 1) {
    // A middle anchor is the font's own middle, as in the PDF painter, not the canvas em-box middle.
    const metrics = cx.measureText("Mg");
    const middleOffset = metrics.fontBoundingBoxAscent || metrics.fontBoundingBoxDescent
      ? (metrics.fontBoundingBoxAscent - metrics.fontBoundingBoxDescent) / 2
      : 0;
    cx.textBaseline = middleOffset ? "alphabetic" : "middle";
    // Vertical dropping is clipping too: an unclipped run keeps every overflow line.
    const lines = layoutFieldLines(op.text, op.boxY, op.clip ? op.h : 0, op.anchorY, op.w, lineHeight, op.wrap, measure);
    for (const line of lines) {
      if (line.text) drawJustifiedLine(cx, line, op, letterSpacing, line.y + middleOffset, glyphWidth);
    }
    return;
  }
  // Alphabetic baseline: captions and any explicitly baseline-anchored box text.
  cx.textBaseline = "alphabetic";
  const lines = layoutBaselineLines(op.text, op.anchorY, op.wrap ? op.w : 0, lineHeight, op.wrap, measure);
  for (const line of lines) {
    if (line.text) drawJustifiedLine(cx, line, op, letterSpacing, line.y, glyphWidth);
  }
}

const DRAWN_KINDS = new Set(["rect", "path", "image", "text"]);

/**
 * What this preview cannot draw on a page, in words, or null when it draws all of it: an operation of a kind it does
 * not know, a `pop_clip` with no open `clip`, or a `clip` still open at the page's end. Never a silent drop.
 */
export function sheetPageProblem(page: SheetOpsPage): string | null {
  let depth = 0;
  for (const op of page.ops as SheetOp[]) {
    if (op.kind === "clip") depth++;
    else if (op.kind === "pop_clip") {
      if (--depth < 0) return "The sheet closes a clip it never opened.";
    } else if (!DRAWN_KINDS.has(op.kind)) return `The sheet has a drawing operation this preview does not know: ${op.kind}.`;
  }
  return depth === 0 ? null : "The sheet leaves a clip open at the end of a page.";
}

/** The first page problem of a document (see sheetPageProblem), or null. */
export function sheetOpsProblem(doc: { pages: SheetOpsPage[] }): string | null {
  for (const page of doc.pages) {
    const problem = sheetPageProblem(page);
    if (problem) return problem;
  }
  return null;
}

function drawOp(cx: CanvasRenderingContext2D, op: SheetOp) {
  cx.save();
  const [a, b, c, d, e, f] = AFFINE(op.matrix);
  cx.transform(a, b, c, d, e, f);
  if (op.kind === "text") drawTextOp(cx, op);
  else drawRuleOp(cx, op);
  cx.restore();
}

/**
 * A group clip's rectangle as its four corners in paper points: the clip's `x`/`y`/`w`/`h` mapped through its own
 * matrix, exactly as the PDF painter builds the clip path (`push_group_clip`), so a rotated or sheared strip clips
 * to its true quadrilateral.
 */
export function clipCorners(op: Pick<SheetOp, "x" | "y" | "w" | "h" | "matrix">): [number, number][] {
  const [a, b, c, d, e, f] = AFFINE(op.matrix);
  const point = (x: number, y: number): [number, number] => [a * x + c * y + e, b * x + d * y + f];
  return [point(op.x, op.y), point(op.x + op.w, op.y), point(op.x + op.w, op.y + op.h), point(op.x, op.y + op.h)];
}

function pushClip(cx: CanvasRenderingContext2D, op: SheetOp) {
  cx.save();
  const corners = clipCorners(op);
  cx.beginPath();
  cx.moveTo(corners[0][0], corners[0][1]);
  for (const [x, y] of corners.slice(1)) cx.lineTo(x, y);
  cx.closePath();
  cx.clip();
}

export function drawPage(cx: CanvasRenderingContext2D, page: SheetOpsPage, size: { width: number; height: number }, paper: string) {
  // Checked before anything is drawn: the save each clip pushes is undone only by its own pop.
  const problem = sheetPageProblem(page);
  if (problem) throw new Error(problem);
  const ops = page.ops as SheetOp[];
  cx.save();
  // Scale from paper points (1/72in) to canvas display units (window points).
  const scale = size.width / page.width;
  cx.scale(scale, scale);
  cx.fillStyle = paper;
  cx.fillRect(0, 0, page.width, page.height);
  for (const op of ops) {
    if (op.kind === "clip") pushClip(cx, op);
    else if (op.kind === "pop_clip") cx.restore();
    else drawOp(cx, op);
  }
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
 * The cells of `page` that print the field the form page focused last (Form guide, page to preview), in canvas display
 * units: every one, whether the field prints once or on several pages.
 */
export function guidedRects(page: SheetOpsPage, size: { width: number; height: number }, previewKey: string): HoverRect[] {
  const scale = size.width / page.width;
  if (!scale || scale <= 0) return [];
  return (page.cells ?? [])
    .filter((cell) => cell.writerKey && guidesCell(previewKey, cell.id, cell.writerKey))
    .map((c) => ({ key: `guide-${c.id}`, x: c.x * scale, y: c.y * scale, w: c.w * scale, h: c.h * scale }));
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
  // The field the form page focused: its boxes on this page stay outlined while Form guide is on.
  const guided = (): HoverRect[] => {
    if (!props.interactive?.() || !props.previewKey || !guideFocusFor(props.previewKey)) return [];
    return guidedRects(props.page(), { width: props.width, height: props.height }, props.previewKey);
  };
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
      <If when={guided().length > 0}>
        <View style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0, pointerEvents: "none" }}>
          <Each of={guided()} key={(r) => r.key}>
            {(r) => (
              <View
                testID="print-guide-box"
                class="rounded-[3px] border-2 border-accent-blue"
                style={{ position: "absolute", left: r().x, top: r().y, width: r().w, height: r().h, pointerEvents: "none" }}
              />
            )}
          </Each>
        </View>
      </If>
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
