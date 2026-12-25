// One preview page drawn natively from bir-sheet `PageOps`: committed sheet data laid out by Rust,
// painted with a canvas instead of a web view or an HTML-derived raster.
import { Canvas, cleanup, computed, effect, Path2D, pixelRatio, platform, signal, token, View, type CanvasRenderingContext2D, type MouseEvent, type PressEvent } from "nsh";
import "../../theme/sheet-fonts";
import { focusPreviewTarget, guideFocusFor, guidesCell, notePreviewClick, resolvePreviewCell, type GuideFocus, type PreviewTarget } from "./focusBridge";
import { sheetGlyphAdvance } from "./sheet-font-metrics";
import { Text } from "../../ui";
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
    const snapped = grid ? snapRect(op, grid.k, isInk(op.fill), grid.edges) : null;
    if (snapped) {
      // On whole device pixels, in the canvas's own units (the page scale and the op's matrix are already in it).
      cx.save();
      cx.resetTransform();
      cx.fillRect(snapped.x / grid!.ratio, snapped.y / grid!.ratio, snapped.w / grid!.ratio, snapped.h / grid!.ratio);
      cx.restore();
    } else {
      cx.fillRect(op.x, op.y, op.w, op.h);
    }
  }
  if (op.stroke && op.stroke !== "none") {
    cx.strokeStyle = op.stroke;
    cx.lineWidth = op.strokeWidth === 0 ? 0.01 : op.strokeWidth ?? 1;
    cx.strokeRect(op.x, op.y, op.w, op.h);
  }
}

/** The device-pixel grid a page is drawn on: `k` device pixels per sheet point, `ratio` device pixels per canvas unit. */
interface PixelGrid {
  k: number;
  ratio: number;
  edges: PageEdges;
}

/**
 * Ink: black and the dark greys of lines and tick boxes (red, green and blue adding up to less than 384). A filled
 * rectangle of ink is a ruled line or a piece of one; lighter fills are areas.
 */
export function isInk(fill: string): boolean {
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(fill.trim());
  if (!m) return false;
  const hex = m[1].length === 3 ? m[1].replace(/./g, (c) => c + c) : m[1];
  const sum = parseInt(hex.slice(0, 2), 16) + parseInt(hex.slice(2, 4), 16) + parseInt(hex.slice(4, 6), 16);
  return sum < 384;
}

/**
 * One edge-to-edge span on whole device pixels. Areas round each edge to the nearest pixel boundary, so two areas
 * that touch share one boundary and nothing shows between them. A line (the thin side of ink) keeps its
 * centre and takes `max(1, round(thickness))` pixels, so lines of one weight are the same number of pixels wherever
 * they fall, and a hairline never thins below a pixel or vanishes. Answers [start, end) in device pixels.
 */
export function snapSpan(a: number, b: number, line: boolean): [number, number] {
  const lo = Math.min(a, b);
  const hi = Math.max(a, b);
  if (line) {
    // To 1e-4 px first: one weight at one scale must not split on float noise at a half pixel.
    const n = Math.max(1, Math.round(Math.round((hi - lo) * 1e4) / 1e4));
    const start = Math.floor((lo + hi) / 2 - n / 2 + 0.5);
    return [start, start + n];
  }
  let start = Math.round(lo);
  let end = Math.round(hi);
  if (end === start && hi > lo) end = start + 1;
  return [start, end];
}

/** A filled rectangle in device pixels: its edges, whether it is ink, and which side is a line's thickness. */
interface DeviceRect {
  x0: number;
  x1: number;
  y0: number;
  y1: number;
  ink: boolean;
}

function deviceRect(op: Pick<SheetOp, "x" | "y" | "w" | "h" | "matrix">, k: number, ink: boolean): DeviceRect | null {
  const [a, b, c, d, e, f] = AFFINE(op.matrix);
  if (Math.abs(b) > 1e-9 || Math.abs(c) > 1e-9 || !(k > 0)) return null;
  const xa = (a * op.x + e) * k;
  const xb = (a * (op.x + op.w) + e) * k;
  const ya = (d * op.y + f) * k;
  const yb = (d * (op.y + op.h) + f) * k;
  return { x0: Math.min(xa, xb), x1: Math.max(xa, xb), y0: Math.min(ya, yb), y1: Math.max(ya, yb), ink };
}

/**
 * Where a page's area edges land, per axis: each edge position (device pixels, as drawn) to the pixel boundary it takes.
 * Built once per page and scale (pageEdges), so areas that touch, or that the sheet leaves a sub-pixel gap or overlap
 * between, meet on one boundary, and an area that meets a line meets the pixel the line is drawn on.
 */
export interface PageEdges {
  x: Map<number, number>;
  y: Map<number, number>;
  /** Each line's thin-side edges, sorted per axis (see LineEdge). */
  lines: { x: LineEdge[]; y: LineEdge[] };
}

/**
 * A line's thin-side edge (device pixels): where it is as drawn, where it lands, the line's span across, which side of
 * the line it is (0 its start, 1 its end), and where the line's other side is as drawn.
 */
type LineEdge = [number, number, number, number, 0 | 1, number];

/**
 * The line edge nearest `v` within LINE_REACH_PX among sorted `lines` whose line runs past `[a, b]` on the other axis,
 * or null: never a line in another row that happens to sit at nearly the same place. Past means, with `whole`, along
 * all of `[a, b]`; without it, anywhere along it or meeting it end to end, to a pixel (line pieces meet at corners).
 * With `side`, only edges on that side of a line that lies outside `v`: a line's end (1) for a line that starts before
 * `v`, a line's start (0) for one that ends after it.
 */
function nearLine(lines: readonly LineEdge[], v: number, a: number, b: number, whole: boolean, side?: 0 | 1): LineEdge | null {
  let lo = 0;
  let hi = lines.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid][0] < v - LINE_REACH_PX) lo = mid + 1;
    else hi = mid;
  }
  let best: LineEdge | null = null;
  for (let i = lo; i < lines.length && lines[i][0] <= v + LINE_REACH_PX; i++) {
    const l = lines[i];
    if (side !== undefined && (l[4] !== side || (side === 1 ? l[5] > v - 0.01 : l[5] < v + 0.01))) continue;
    if (whole ? l[2] > a + 0.01 || l[3] < b - 0.01 : l[3] < a - 1 || l[2] > b + 1) continue;
    if (!best || Math.abs(l[0] - v) < Math.abs(best[0] - v)) best = l;
  }
  return best;
}

/** Area edges this close (device pixels) to the one before share its boundary (pageEdges). */
const WELD_PX = 0.5;
/** How far (device pixels) an edge looks for a line's edge to meet. */
const LINE_REACH_PX = 1;

/**
 * The page's edges on whole device pixels. Lines first: the thin side of each ink rectangle is placed as snapSpan places
 * it (whole pixels, its centre kept); those edges, with where they land and the line's span across, are kept per axis
 * for snapRect (a piece ending at a crossing line, or an area with a line along its side, takes that line's boundary).
 * Then the area edges of each axis, sorted, form runs (each next edge within WELD_PX of the one before, the whole run
 * under one pixel) that share one boundary: that of the line edge within LINE_REACH_PX of one of them unless it moves
 * one a pixel or more, else the one nearest the run's middle. Areas that touch, or that the sheet leaves a sub-pixel
 * gap or overlap between, so meet on one boundary, and no edge moves a pixel or more.
 */
export function pageEdges(ops: readonly SheetOp[], k: number): PageEdges {
  const lines = { x: [] as LineEdge[], y: [] as LineEdge[] };
  const areas = { x: [] as number[], y: [] as number[] };
  for (const op of ops) {
    if (op.kind !== "rect" || !op.fill || op.fill === "none") continue;
    const r = deviceRect(op, k, isInk(op.fill));
    if (!r) continue;
    if (r.ink) {
      const horizontal = r.y1 - r.y0 <= r.x1 - r.x0;
      if (horizontal) {
        const [s0, e0] = snapSpan(r.y0, r.y1, true);
        lines.y.push([r.y0, s0, r.x0, r.x1, 0, r.y1], [r.y1, e0, r.x0, r.x1, 1, r.y0]);
      } else {
        const [s0, e0] = snapSpan(r.x0, r.x1, true);
        lines.x.push([r.x0, s0, r.y0, r.y1, 0, r.x1], [r.x1, e0, r.y0, r.y1, 1, r.x0]);
      }
    } else {
      areas.x.push(r.x0, r.x1);
      areas.y.push(r.y0, r.y1);
    }
  }
  lines.x.sort((p, q) => p[0] - q[0]);
  lines.y.sort((p, q) => p[0] - q[0]);
  const weld = (values: number[], lines: LineEdge[]) => {
    const out = new Map<number, number>();
    const sorted = [...new Set(values)].sort((p, q) => p - q);
    for (let i = 0; i < sorted.length; ) {
      let j = i + 1;
      while (j < sorted.length && sorted[j] - sorted[j - 1] < WELD_PX && sorted[j] - sorted[i] < 1) j++;
      // One boundary for the run: the line edge nearest any of its edges (lines anywhere on the page sit on the grid the
      // rows share) unless that moves one of them a pixel or more, else the boundary nearest its middle. So an area edge
      // beside a line that runs along only part of its side may take that line's start and reach under the line: that
      // relies on bir-sheet painting line pieces after the areas they meet (ops.rs `rule_paint_order`), so the line
      // stays on top.
      let anchor: LineEdge | null = null;
      let from = 0;
      for (let n = i; n < j; n++) {
        const l = nearLine(lines, sorted[n], -Infinity, Infinity, false);
        if (l && (!anchor || Math.abs(l[0] - sorted[n]) < Math.abs(anchor[0] - from))) [anchor, from] = [l, sorted[n]];
      }
      const target = anchor && Math.abs(anchor[1] - sorted[i]) < 1 && Math.abs(anchor[1] - sorted[j - 1]) < 1 ? anchor[1] : Math.round((sorted[i] + sorted[j - 1]) / 2);
      for (let n = i; n < j; n++) out.set(sorted[n], target);
      i = j;
    }
    return out;
  };
  return { x: weld(areas.x, lines.x), y: weld(areas.y, lines.y), lines };
}

/**
 * A filled rectangle op on whole device pixels, or null when its matrix rotates or shears it, or when its area welds to
 * nothing (a sliver between neighbours, which cover it): it is then drawn as it is. `k` maps sheet points to device
 * pixels; the op's matrix maps its own units to sheet points. The thin side of ink snaps as a line (snapSpan); an end of
 * its length that meets a crossing line takes that line's boundary; every edge of an area takes the page's welded
 * boundary (`edges`, from pageEdges); without `edges`, the nearest.
 */
export function snapRect(op: Pick<SheetOp, "x" | "y" | "w" | "h" | "matrix">, k: number, ink: boolean, edges?: PageEdges): { x: number; y: number; w: number; h: number } | null {
  const r = deviceRect(op, k, ink);
  if (!r) return null;
  const horizontal = r.y1 - r.y0 <= r.x1 - r.x0;
  // An end of a line piece that meets a line running past it (within a pixel) takes that line's boundary, so a piece
  // ending at a crossing line leaves no notch (T, cross, corners); other ends round to the nearest. An end prefers the
  // line it ends on (one reaching past it) to one that ends at the same place.
  const meet = (v: number, lines: readonly LineEdge[], a: number, b: number, side: 0 | 1) =>
    (nearLine(lines, v, a, b, false, side) ?? nearLine(lines, v, a, b, false))?.[1] ?? Math.round(v);
  // An area edge with a line outside it (reaching past the edge) along its whole side takes that line's boundary: the
  // area meets the line with no light pixel and does not paint over it, and a neighbour on the line's other side meets
  // it too. Its start meets a line's end, its end a line's start. Any other edge takes its run's boundary (pageEdges).
  const area = (a: number, b: number, map: Map<number, number> | undefined, lines: readonly LineEdge[] | undefined, c: number, d: number): [number, number] => [
    (lines ? nearLine(lines, a, c, d, true, 1)?.[1] : undefined) ?? map?.get(a) ?? Math.round(a),
    (lines ? nearLine(lines, b, c, d, true, 0)?.[1] : undefined) ?? map?.get(b) ?? Math.round(b),
  ];
  const length = (a: number, b: number, lines: readonly LineEdge[] | undefined, c: number, d: number): [number, number] => {
    if (!lines) return snapSpan(a, b, false);
    const s0 = meet(a, lines, c, d, 1);
    const e0 = meet(b, lines, c, d, 0);
    return e0 > s0 ? [s0, e0] : [s0, s0 + 1];
  };
  const [sx0, sx1] = ink && !horizontal ? snapSpan(r.x0, r.x1, true) : ink ? length(r.x0, r.x1, edges?.lines.x, r.y0, r.y1) : area(r.x0, r.x1, edges?.x, edges?.lines.x, r.y0, r.y1);
  const [sy0, sy1] = ink && horizontal ? snapSpan(r.y0, r.y1, true) : ink ? length(r.y0, r.y1, edges?.lines.y, r.x0, r.x1) : area(r.y0, r.y1, edges?.y, edges?.lines.y, r.x0, r.x1);
  if (sx1 <= sx0 || sy1 <= sy0) return null;
  return { x: sx0, y: sy0, w: sx1 - sx0, h: sy1 - sy0 };
}

/** pageEdges of the page last drawn, per scale: a page redraws on every scroll and zoom frame. */
const edgesCache = new WeakMap<object, { k: number; edges: PageEdges }>();

function edgesFor(page: SheetOpsPage, k: number): PageEdges {
  const hit = edgesCache.get(page);
  if (hit && hit.k === k) return hit.edges;
  const edges = pageEdges(page.ops as SheetOp[], k);
  edgesCache.set(page, { k, edges });
  return edges;
}

/** Set while a page is drawn on the device-pixel grid (drawPage with a pixel ratio). */
let grid: PixelGrid | null = null;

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
  try {
    const [a, b, c, d, e, f] = AFFINE(op.matrix);
    cx.transform(a, b, c, d, e, f);
    if (op.kind === "text") drawTextOp(cx, op);
    else drawRuleOp(cx, op);
  } finally {
    cx.restore();
  }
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

/** Clips to a clip op's rectangle (mapped through its matrix); drawPage saves before and counts that save. */
function applyClip(cx: CanvasRenderingContext2D, op: SheetOp) {
  const corners = clipCorners(op);
  cx.beginPath();
  cx.moveTo(corners[0][0], corners[0][1]);
  for (const [x, y] of corners.slice(1)) cx.lineTo(x, y);
  cx.closePath();
  cx.clip();
}

/**
 * Draws one page. With `ratio` (device pixels per canvas unit: the scale of the window the canvas is in), filled
 * rectangles land on whole device pixels (snapRect); without it every op is drawn at its exact geometry, as the
 * rendered-parity shots compare it with the PDF.
 */
export function drawPage(cx: CanvasRenderingContext2D, page: SheetOpsPage, size: { width: number; height: number }, paper: string, ratio?: number) {
  // Checked before anything is drawn: the save each clip pushes is undone only by its own pop.
  const problem = sheetPageProblem(page);
  if (problem) throw new Error(problem);
  const ops = page.ops as SheetOp[];
  // Scale from paper points (1/72in) to canvas display units (window points).
  const scale = size.width / page.width;
  // Worked out before the first save: nothing to undo if it throws.
  const pixelGrid = ratio && ratio > 0 ? { k: scale * ratio, ratio, edges: edgesFor(page, scale * ratio) } : null;
  cx.save();
  cx.scale(scale, scale);
  let open = 0;
  grid = pixelGrid;
  try {
    cx.fillStyle = paper;
    cx.fillRect(0, 0, page.width, page.height);
    for (const op of ops) {
      if (op.kind === "clip") {
        // Counted as soon as it is made, so a clip that fails is still undone.
        cx.save();
        open++;
        applyClip(cx, op);
      } else if (op.kind === "pop_clip") {
        cx.restore();
        open--;
      } else drawOp(cx, op);
    }
  } finally {
    // A draw that throws mid-page leaves no clip applied to what the canvas draws next.
    for (; open > 0; open--) cx.restore();
    grid = null;
    cx.restore();
  }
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
  /** The printed cells the rectangles stand for. */
  cells: SheetCell[];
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
  if (target.mode === "single") return { groupId: target.groupId, target, rects: [toDisplay(hit.cell)], cells: [hit.cell] };
  const group = (page.cells ?? []).filter((cell) => resolvePreviewCell(previewKey, cell.id, cell.writerKey)?.groupId === target.groupId);
  const cells = group.length > 0 ? group : [hit.cell];
  if (target.mode === "multi") {
    return { groupId: target.groupId, target, rects: cells.map((c, idx) => ({ ...toDisplay(c), key: `${c.id}-${idx}` })), cells };
  }
  const others = (page.cells ?? []).filter((cell) => !cells.includes(cell));
  const rects = guidePlaces(cells, others).map((place, idx) => {
    const box = boundsOf(place.map(toDisplay));
    return { key: idx === 0 ? `${target.groupId}-union` : `${target.groupId}-union-${idx}`, ...box };
  });
  return { groupId: target.groupId, target, rects, cells };
}

/** The smallest rectangle round `rects`. */
function boundsOf(rects: { x: number; y: number; w: number; h: number }[]): { x: number; y: number; w: number; h: number } {
  const x = Math.min(...rects.map((r) => r.x));
  const y = Math.min(...rects.map((r) => r.y));
  return { x, y, w: Math.max(...rects.map((r) => r.x + r.w)) - x, h: Math.max(...rects.map((r) => r.y + r.h)) - y };
}

/** Whether two rectangles share more than a hairline (1 pt each way): boxes that only touch do not overlap. */
export function overlaps(a: { x: number; y: number; w: number; h: number }, b: { x: number; y: number; w: number; h: number }): boolean {
  const w = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
  const h = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
  return w > 1 && h > 1;
}

/** Whether two rectangles touch or overlap, give or take 2 pt (a comb's cells, a name over its second line). */
function touches(a: SheetCell, b: SheetCell): boolean {
  const gap = 2;
  return a.x <= b.x + b.w + gap && b.x <= a.x + a.w + gap && a.y <= b.y + b.h + gap && b.y <= a.y + a.h + gap;
}

/**
 * The places one field's or one table row's printed boxes sit in on a page, each drawn as one guide box. Boxes that
 * touch are one place; two places are one box only when the rectangle round both covers no other printed box (a peso
 * comb and its centavos). 1700's Schedule 1 row prints its name and TIN up top and its amounts in "Continuation of
 * Schedule 1": two places, so two boxes, never one rectangle over the rows and headings between them. A box of
 * `others` that a place's own box already overlaps does not keep places apart.
 */
export function guidePlaces(cells: SheetCell[], others: SheetCell[]): SheetCell[][] {
  const places: SheetCell[][] = [];
  const placed = new Set<number>();
  for (let first = 0; first < cells.length; first++) {
    if (placed.has(first)) continue;
    placed.add(first);
    const place = [cells[first]];
    for (let at = 0; at < place.length; at++) {
      for (let next = 0; next < cells.length; next++) {
        if (!placed.has(next) && touches(place[at], cells[next])) {
          placed.add(next);
          place.push(cells[next]);
        }
      }
    }
    places.push(place);
  }
  const coversNothingElse = (place: SheetCell[]) => {
    const box = boundsOf(place);
    return !others.some((other) => overlaps(box, other) && !place.some((own) => overlaps(own, other)));
  };
  let joinedTwo = true;
  while (joinedTwo) {
    joinedTwo = false;
    for (let a = 0; a < places.length && !joinedTwo; a++) {
      for (let b = a + 1; b < places.length && !joinedTwo; b++) {
        const joined = [...places[a], ...places[b]];
        if (coversNothingElse(joined)) {
          places[a] = joined;
          places.splice(b, 1);
          joinedTwo = true;
        }
      }
    }
  }
  return places;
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
 * The box the preview's user clicked last, one per preview (by its key) across every page of it: a click on any box, a
 * locked or computed one too, outlines it alone, and a click on empty paper outlines nothing. `owner` is the page
 * (SheetCanvas) the box is on. `seq` is the form page's focus (GuideFocus.seq) when the click came, and `rowId` the
 * row the click reveals on the form page (null for a box with a note, empty paper, or a page that took no reveal).
 * The focus the reveal puts in that row (GuideFocus.reveal) is the click's own (`ownSeq`): the clicked field, or for a
 * locked box the row's first open box. Any other focus is the filer's, a field of that row included when the reveal
 * focused no field (an empty schedule row's Add row) or was stopped, and the form page leads from then on: the box is
 * dropped for good and the focused field is outlined again (guidedRects), the field focused before the click included.
 */
interface CurrentBox {
  owner: object;
  hit: HoveredHighlight | null;
  seq: number | null;
  rowId: string | null;
  ownSeq: number | null;
  dropped: boolean;
}

const currentBoxes = signal<ReadonlyMap<string, CurrentBox>>(new Map());

function withBox(previewKey: string, box: CurrentBox | null): void {
  const next = new Map(currentBoxes());
  if (box) next.set(previewKey, box);
  else next.delete(previewKey);
  currentBoxes.set(next);
}

/**
 * The current box of the preview of `previewKey` while the form page has not taken the lead since the click, or null.
 * Reading it notes what the form page's focus did since (the click's own reveal, or the filer's focus that ends it).
 */
function liveBox(previewKey: string): CurrentBox | null {
  const box = currentBoxes().get(previewKey);
  if (!box || box.dropped) return null;
  const focus = guideFocusFor(previewKey);
  if (focus === null || focus.seq === box.seq || focus.seq === box.ownSeq) return box;
  if (box.ownSeq === null && box.rowId !== null && focus.reveal === true && focus.row === box.rowId) {
    box.ownSeq = focus.seq;
    return box;
  }
  box.dropped = true;
  return null;
}

/**
 * A press on the page `owner` draws, at `hit` (null on empty paper). The pressed box becomes the preview's one current
 * box, and every other outline on every page goes. A box an editor field shows leads to its field; a box with a note
 * leaves the form as it is. The box is in place before the form page hears of the click, so the focus the click
 * causes is known as the click's own however soon it comes.
 */
export function pressPreviewBox(previewKey: string, owner: object, hit: HoveredHighlight | null): void {
  const reveals = hit !== null && hit.target.note === undefined;
  const box: CurrentBox = { owner, hit, seq: guideFocusFor(previewKey)?.seq ?? null, rowId: reveals ? hit.target.rowId : null, ownSeq: null, dropped: false };
  withBox(previewKey, box);
  notePreviewClick(previewKey);
  if (reveals && !focusPreviewTarget(previewKey, hit.target)) box.rowId = null;
}

/** The current box when it is on `owner`'s page, or null: it is on another page, the paper was clicked, or the form leads. */
export function currentPreviewBox(previewKey: string, owner: object): HoveredHighlight | null {
  const box = liveBox(previewKey);
  return box && box.owner === owner ? box.hit : null;
}

/** Whether the field the form page focused is outlined on the preview (guidedRects): no click on the preview leads. */
export function formGuideShown(previewKey: string): boolean {
  return guideFocusFor(previewKey) !== null && liveBox(previewKey) === null;
}

/**
 * Whether `focus` is one a click on the preview of `previewKey` caused (its reveal of the clicked row): the preview
 * stays where the click was, and does not scroll to the field's first printed box.
 */
export function focusFromPress(previewKey: string, focus: GuideFocus): boolean {
  const box = liveBox(previewKey);
  return box !== null && box.ownSeq === focus.seq;
}

/** Whether the box clicked last on the preview of `previewKey` is on another page than `owner`'s (or the paper there was clicked). */
export function pressedElsewhere(previewKey: string, owner: object): boolean {
  const box = liveBox(previewKey);
  return box !== null && box.owner !== owner;
}

/** Forgets the current box of the preview of `previewKey` once the form page has taken the lead. */
export function settlePreviewBox(previewKey: string): void {
  if (currentBoxes().has(previewKey) && liveBox(previewKey) === null) withBox(previewKey, null);
}

/** Lets go of the current box when it is on `owner`'s page (the page is no longer interactive, or it has gone). */
export function releasePreviewBox(owner: object): void {
  for (const [key, box] of currentBoxes()) if (box.owner === owner) withBox(key, null);
}

/**
 * Device pixels per point for a canvas in a window of its own (the print preview): that window's scale, which follows it
 * to a screen of another density; `pixelRatio()` (the main window's screen) where the window reports none (off the
 * desktops, before it shows).
 */
export function windowPixelRatio(windowScale: number | null | undefined, fallback: number): number {
  return windowScale !== null && windowScale !== undefined && windowScale > 0 ? windowScale : fallback;
}

/**
 * windowPixelRatio as one reactive value: it changes only when the scale does, so a window's moves, resizes and focus
 * changes (which change its state, not its scale) do not redraw the canvases that read it.
 */
export function windowScale(state: () => { scaleFactor: number } | null | undefined, fallback: () => number): () => number {
  return computed(() => windowPixelRatio(state()?.scaleFactor, fallback()));
}

/**
 * A printed page of the preview as a canvas. `page` is the row's accessor (it re-reads when the document changes);
 * `width`/`height` are the shown size in window points. `interactive` (the desktop's Field links toggle) turns on
 * the hover bounding boxes and the click-to-focus.
 */
export function SheetCanvas(props: {
  page: () => SheetOpsPage;
  /** Device pixels per point of the window the canvas is in (reactive); `pixelRatio()` without it. */
  pixelRatio?: () => number;
  width: number;
  height: number;
  testID?: string;
  previewKey?: string;
  interactive?: () => boolean;
}) {
  const hovered = signal<HoveredHighlight | null>(null);
  // This page, as the owner of the preview's current box (pressPreviewBox): the box clicked last on any page.
  const owner = {};
  const current = (): HoveredHighlight | null => (props.previewKey ? currentPreviewBox(props.previewKey, owner) : null);
  // The hovered box only adds its light fill, over any box but the current one, which shows it already.
  const hoverFill = (): HoveredHighlight | null => {
    const h = hovered();
    return h && h.groupId !== current()?.groupId ? h : null;
  };
  effect(() => {
    if (!props.interactive?.()) {
      if (hovered() !== null) hovered.set(null);
      releasePreviewBox(owner);
    }
  });
  // A page that goes (the preview closes, or the pages are made again for another page count) takes its box along.
  cleanup(() => releasePreviewBox(owner));
  // A press on another page ends this page's hover too: the pointer may have left it with no leave event (the form
  // window came forward, or a touch).
  effect(() => {
    if (props.previewKey && pressedElsewhere(props.previewKey, owner)) hovered.set(null);
  });
  // Once the form page leads, the clicked box is gone for good, and so is the hover: the filer is on the form page, and
  // the pointer may have left this page with no leave event. The next move over a box shows its fill again.
  effect(() => {
    if (!props.previewKey) return;
    settlePreviewBox(props.previewKey);
    if (formGuideShown(props.previewKey)) hovered.set(null);
  });
  // The field the form page focused: its boxes on this page stay outlined while Form guide is on, until a click on the
  // preview makes another box the current one.
  const guided = (): HoverRect[] => {
    if (!props.interactive?.() || !props.previewKey || !formGuideShown(props.previewKey)) return [];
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
    hovered.set(hit);
    pressPreviewBox(props.previewKey, owner, hit);
  };
  // Where a hovered box's note sits: under its box, kept inside the page.
  const NOTE_W = 260;
  const noteAt = (): { text: string; x: number; y: number } | null => {
    const h = hovered() ?? current();
    const r = h?.rects[0];
    if (!h?.target.note || !r) return null;
    const x = Math.max(0, Math.min(r.x, props.width - NOTE_W));
    const below = r.y + r.h + 4;
    const y = below + 40 > props.height ? Math.max(0, r.y - 44) : below;
    return { text: h.target.note, x, y };
  };
  return (
    <View style={{ position: "relative", width: props.width, height: props.height }}>
      <Canvas
        testID={props.testID}
        class="bg-paper shadow-md"
        style={{ width: props.width, height: props.height }}
        draw={(cx, size) => drawPage(cx, props.page(), size, token("paper"), props.pixelRatio?.() ?? pixelRatio())}
        onMouseMove={move}
        onMouseLeave={() => hovered.set(null)}
        onPress={press}
      />
      <If when={guided().length > 0}>
        <View style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0, pointerEvents: "none" }}>
          <Each of={guided()} key={(r) => r.key}>
            {(r) => (
              <View
                testID={`print-${r().key}`}
                class="rounded-[3px] border-2 border-accent-blue"
                style={{ position: "absolute", left: r().x, top: r().y, width: r().w, height: r().h, pointerEvents: "none" }}
              />
            )}
          </Each>
        </View>
      </If>
      <If when={current() !== null}>
        <View testID="print-hover-box" style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0, pointerEvents: "none" }}>
          <Each of={current()?.rects ?? []} key={(r) => r.key}>
            {(r) => (
              <View
                class="rounded-[3px] border-2 border-accent-blue bg-accent-blue/15"
                style={{ position: "absolute", left: r().x, top: r().y, width: r().w, height: r().h, pointerEvents: "none" }}
              />
            )}
          </Each>
        </View>
      </If>
      <If when={hoverFill() !== null}>
        <View testID="print-hover-fill" style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0, pointerEvents: "none" }}>
          <Each of={hoverFill()?.rects ?? []} key={(r) => r.key}>
            {(r) => (
              <View
                class="rounded-[3px] bg-accent-blue/15"
                style={{ position: "absolute", left: r().x, top: r().y, width: r().w, height: r().h, pointerEvents: "none" }}
              />
            )}
          </Each>
        </View>
      </If>
      <If when={noteAt() !== null}>
        <View style={{ position: "absolute", top: 0, right: 0, bottom: 0, left: 0, pointerEvents: "none" }}>
          <View
            testID="print-hover-note"
            class="max-w-64 rounded-(--radius-ctl) border border-border bg-raised px-2 py-1 shadow-md"
            style={{ position: "absolute", left: noteAt()?.x ?? 0, top: noteAt()?.y ?? 0, maxWidth: NOTE_W, pointerEvents: "none" }}
          >
            <Text variant="meta">{noteAt()?.text ?? ""}</Text>
          </View>
        </View>
      </If>
    </View>
  );
}
