// One preview sheet drawn natively from the legacy static-HTML oracle: macOS and Windows keep this
// canvas until their committed-sheet PageOps runs pass; Linux and Android use SheetCanvas instead.
import { Canvas, effect, Path2D, platform, signal, token, View, type CanvasRenderingContext2D, type MouseEvent, type PressEvent } from "nsh";
import "../../theme/sheet-fonts";
import { focusPreviewTarget, resolvePreviewCell, type PreviewTarget } from "./focusBridge";
import type { SheetCell, SheetFormPage, SheetPaper, SheetRule, SheetText } from "./native";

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

function drawRule(cx: CanvasRenderingContext2D, rule: SheetRule) {
  cx.save();
  const [a, b, c, d, e, f] = AFFINE(rule.matrix);
  cx.transform(a, b, c, d, e, f);
  if (rule.image) {
    if (rule.href) cx.drawImage(rule.href, rule.x, rule.y, rule.w, rule.h);
  } else if (rule.path) {
    const p = new Path2D(rule.path);
    if (rule.fill && rule.fill !== "none") {
      cx.fillStyle = rule.fill;
      cx.fill(p, rule.fillRule === "evenodd" ? "evenodd" : "nonzero");
    }
    if (rule.stroke && rule.stroke !== "none") {
      cx.strokeStyle = rule.stroke;
      cx.lineWidth = rule.strokeWidth || 1;
      cx.stroke(p);
    }
  } else if (rule.fill && rule.fill !== "none") {
    cx.fillStyle = rule.fill;
    cx.fillRect(rule.x, rule.y, rule.w, rule.h);
  }
  cx.restore();
}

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
  cx.font = `${t.italic ? "italic " : ""}${t.weight} ${t.size}px "${canvasFamily(t.family, platform.os)}"`;
  cx.fillStyle = t.color;
  if (t.w > 0 && t.h > 0) {
    // Field value: clipped to its content box, vertically centered
    cx.beginPath();
    cx.rect(t.x, t.y, t.w + (t.align === 2 ? 2 : 0), t.h);
    cx.clip();
    cx.textAlign = t.align === 1 ? "center" : t.align === 2 ? "right" : "left";
    cx.textBaseline = "middle";
    const drawX = t.align === 1 ? t.x + t.w / 2 : t.align === 2 ? t.x + t.w : t.x;
    const lh = t.lineHeight && t.lineHeight > 0 ? t.lineHeight : t.size * 1.2;
    const lines = layoutFieldLines(t.text, t.y, t.h, t.midY, t.w, lh, Boolean(t.wrap), (s) => cx.measureText(s).width);
    for (const line of lines) {
      if (!line.text) continue;
      if (t.letterSpacing && t.letterSpacing !== 0 && line.text.length > 1) {
        const naturalWidth = cx.measureText(line.text).width;
        if (naturalWidth > 0) {
          cx.save();
          const targetWidth = Math.max(0, naturalWidth + (line.text.length - 1) * t.letterSpacing);
          const lsScale = targetWidth / naturalWidth;
          cx.translate(drawX, 0);
          cx.scale(lsScale, 1.0);
          cx.translate(-drawX, 0);
          cx.fillText(line.text, drawX, line.y);
          cx.restore();
          continue;
        }
      }
      cx.fillText(line.text, drawX, line.y);
    }
  } else {
    // Caption run: left-aligned at (t.x, baseline). The CSS transform-origin Y is the exact baseline offset.
    cx.textAlign = "left";
    cx.textBaseline = "alphabetic";
    const baseY = t.y + t.origin[1];
    const ls = t.letterSpacing || 0;
    const runs = layoutWordSpacedRuns(t.text, t.wordSpacing || 0, ls, (s) => cx.measureText(s).width);
    if (runs !== null) {
      for (const run of runs) {
        const x = t.x + run.xOffset;
        if (ls !== 0 && run.word.length > 1) {
          const nw = cx.measureText(run.word).width;
          if (nw > 0) {
            const tw = Math.max(0, nw + (run.word.length - 1) * ls);
            cx.save();
            cx.translate(x, 0);
            cx.scale(tw / nw, 1.0);
            cx.translate(-x, 0);
            cx.fillText(run.word, x, baseY);
            cx.restore();
            continue;
          }
        }
        cx.fillText(run.word, x, baseY);
      }
    } else {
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
      cx.fillText(t.text, t.x, baseY);
    }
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

function drawSheet(cx: CanvasRenderingContext2D, sheet: SheetPaper, size: { width: number; height: number }, paper: string) {
  cx.save();
  // Scale from sheet points (1/72in) to canvas display units (window points).
  // At 100% zoom, size.width is sheet.width * SHEET_PT (793.7 for A4), so scale = 4/3.
  const scale = size.width / sheet.width;
  cx.scale(scale, scale);
  // The paper stays white whatever the theme (the web view's page did the same): the theme's `paper`.
  cx.fillStyle = paper;
  cx.fillRect(0, 0, sheet.width, sheet.height);
  for (const page of sheet.pages) drawPage(cx, page);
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

/** The cell of `page` under the form-page point, or null: the smallest box wins where cells overlap. */
function hitCell(page: SheetFormPage, formX: number, formY: number, previewKey: string): { cell: SheetCell; target: PreviewTarget } | null {
  let best: { cell: SheetCell; target: PreviewTarget; area: number } | null = null;
  for (const cell of page.cells ?? []) {
    if (!cell.writerKey) continue;
    if (formX < cell.x - 2 || formX > cell.x + cell.w + 2 || formY < cell.y - 2 || formY > cell.y + cell.h + 2) continue;
    const target = resolvePreviewCell(previewKey, cell.id, cell.writerKey);
    if (!target) continue;
    const area = cell.w * cell.h;
    if (!best || area < best.area) best = { cell, target, area };
  }
  return best;
}

/** What the pointer at `pos` (canvas display units) hovers on `sheet`, or null: nothing mapped, or no cell. */
export function computeHit(
  pos: { x: number; y: number },
  sheet: SheetPaper,
  size: { width: number; height: number },
  previewKey: string,
): HoveredHighlight | null {
  const scale = size.width / sheet.width;
  if (!scale || scale <= 0) return null;
  const ptX = pos.x / scale;
  const ptY = pos.y / scale;

  for (const page of sheet.pages) {
    const sx = page.transform[0] || 1;
    const sy = page.transform[3] || 1;
    const tx = page.transform[4] || 0;
    const ty = page.transform[5] || 0;
    const formX = (ptX - tx) / sx;
    const formY = (ptY - ty) / sy;

    const hit = hitCell(page, formX, formY, previewKey);
    if (!hit) continue;

    // A cell's display rectangle: form-page points through the page's affine, then the sheet's scale.
    const toDisplay = (c: SheetCell): HoverRect => ({
      key: c.id,
      x: (c.x * sx + tx) * scale,
      y: (c.y * sy + ty) * scale,
      w: c.w * sx * scale,
      h: c.h * sy * scale,
    });

    const target = hit.target;
    if (target.mode === "single") {
      return { groupId: target.groupId, target, rects: [toDisplay(hit.cell)] };
    }
    // The group's cells: every cell of this page resolving to the same group.
    const group = (page.cells ?? []).filter((cell) => {
      const resolved = resolvePreviewCell(previewKey, cell.id, cell.writerKey);
      return resolved?.groupId === target.groupId;
    });
    const cells = group.length > 0 ? group : [hit.cell];
    if (target.mode === "multi") {
      // The index keeps the key unique: a Rule 6 cell and its continuation band share the cell id.
      return { groupId: target.groupId, target, rects: cells.map((c, idx) => ({ ...toDisplay(c), key: `${c.id}-${idx}` })) };
    }
    // "union": one bounding box around the whole group (a schedule row, a money join's peso and cents).
    const rects = cells.map((c) => toDisplay(c));
    const minX = Math.min(...rects.map((r) => r.x));
    const minY = Math.min(...rects.map((r) => r.y));
    const maxX = Math.max(...rects.map((r) => r.x + r.w));
    const maxY = Math.max(...rects.map((r) => r.y + r.h));
    return { groupId: target.groupId, target, rects: [{ key: `${target.groupId}-union`, x: minX, y: minY, w: maxX - minX, h: maxY - minY }] };
  }
  return null;
}

/**
 * A sheet of the preview as a canvas. `sheet` is the row's accessor (it re-reads when the document changes);
 * `width`/`height` are the shown size in window points, as `PreviewWindow.shown` computes for the pictures.
 * `interactive` (the desktop's Field links toggle) turns on the hover bounding boxes and the click-to-focus.
 */
export function HtmlSheetCanvas(props: {
  sheet: () => SheetPaper;
  width: number;
  height: number;
  testID?: string;
  previewKey?: string;
  interactive?: () => boolean;
}) {
  /** The hover highlight; the static canvas never repaints for it (the overlay is a sibling, not the canvas). */
  const hovered = signal<HoveredHighlight | null>(null);
  // Toggled off: the boxes go at once, wherever the pointer is.
  effect(() => {
    if (!props.interactive?.() && hovered() !== null) hovered.set(null);
  });
  const hitAt = (pos: { x: number; y: number }): HoveredHighlight | null => {
    if (!props.interactive?.() || !props.previewKey) return null;
    return computeHit(pos, props.sheet(), { width: props.width, height: props.height }, props.previewKey);
  };
  const move = (e: MouseEvent) => {
    if (!props.interactive?.()) {
      if (hovered() !== null) hovered.set(null);
      return;
    }
    const hit = hitAt(e.position);
    // No churn while the pointer moves inside the same field: the overlay only redraws across group borders.
    if ((hit?.groupId ?? null) !== (hovered()?.groupId ?? null)) hovered.set(hit);
  };
  // Field links off (or a mobile preview): a press on the sheet does nothing at all.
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
        draw={(cx, size) => drawSheet(cx, props.sheet(), size, token("paper"))}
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
                style={{
                  position: "absolute",
                  left: r().x,
                  top: r().y,
                  width: r().w,
                  height: r().h,
                  pointerEvents: "none",
                }}
              />
            )}
          </Each>
        </View>
      </If>
    </View>
  );
}
