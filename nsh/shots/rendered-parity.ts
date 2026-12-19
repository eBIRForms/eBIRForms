// Rendered parity helpers for the print shots: the same committed PageOps are painted by
// the platform canvas (through OffscreenCanvas, the platform's own rasterizer) and compared
// with Poppler's raster of the PDF written from those PageOps. The two rasterizers antialias
// differently, so the comparison is ink coverage with a one-pixel tolerance, not byte equality.
import { Buffer } from "buffer";
import { OffscreenCanvas } from "nsh";
import { drawPage } from "../screens/print/SheetCanvas";
import type { SheetOpsPage } from "../screens/print/native";
import { decodePng, type Raster } from "./pixels";

export { decodePng as decodePngRaster } from "./pixels";

/** The page drawn by the platform canvas at 96 DPI (one CSS pixel at 100%). */
export interface RenderedOpsPage {
  raster: Raster;
  png: Uint8Array;
}

export async function renderOpsPagePng(page: SheetOpsPage): Promise<RenderedOpsPage> {
  const width = Math.ceil((page.width * 4) / 3);
  const height = Math.ceil((page.height * 4) / 3);
  const canvas = new OffscreenCanvas(width, height);
  const cx = canvas.getContext("2d");
  drawPage(cx, page, { width, height }, "#ffffff");
  const blob = await canvas.convertToBlob({ type: "image/png", scale: 1 });
  const png = new Uint8Array(await blob.arrayBuffer());
  return { raster: decodePng(png), png };
}

export async function renderOpsPage(page: SheetOpsPage): Promise<Raster> {
  return (await renderOpsPagePng(page)).raster;
}

/** A base64 PNG as a raster. */
export function decodeBase64Png(png: string): Raster {
  return decodePng(Buffer.from(png, "base64"));
}

export interface RasterParity {
  width: number;
  height: number;
  canvasCoverage: number;
  pdfCoverage: number;
  areaRatio: number;
  darknessRatio: number;
  maxBoxDelta: number;
  canvasInk: number;
  pdfInk: number;
  canvasBox: [number, number, number, number];
  pdfBox: [number, number, number, number];
}

function inkMask(raster: Raster, width: number, height: number, threshold = 250): boolean[] {
  const mask = new Array<boolean>(width * height).fill(false);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const [r, g, b] = raster.at(x, y);
      mask[y * width + x] = r < threshold || g < threshold || b < threshold;
    }
  }
  return mask;
}

function dilate(mask: boolean[], width: number, height: number, radius: number): boolean[] {
  const out = new Array<boolean>(mask.length).fill(false);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (!mask[y * width + x]) continue;
      for (let dy = -radius; dy <= radius; dy++) {
        for (let dx = -radius; dx <= radius; dx++) {
          const xx = x + dx;
          const yy = y + dy;
          if (xx >= 0 && xx < width && yy >= 0 && yy < height) out[yy * width + xx] = true;
        }
      }
    }
  }
  return out;
}

function coverage(mask: boolean[], otherWide: boolean[]): [number, number] {
  let ink = 0;
  let hit = 0;
  for (let index = 0; index < mask.length; index++) {
    if (!mask[index]) continue;
    ink += 1;
    if (otherWide[index]) hit += 1;
  }
  return [hit, ink];
}

function bbox(mask: boolean[], width: number, height: number): [number, number, number, number] {
  let minX = width;
  let minY = height;
  let maxX = -1;
  let maxY = -1;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (!mask[y * width + x]) continue;
      minX = Math.min(minX, x);
      minY = Math.min(minY, y);
      maxX = Math.max(maxX, x);
      maxY = Math.max(maxY, y);
    }
  }
  if (maxX < 0) throw new Error("the rendered page has no ink");
  return [minX, minY, maxX, maxY];
}

export function compareRasterParity(canvasRaster: Raster, pdfRaster: Raster): RasterParity {
  const width = Math.min(canvasRaster.width, pdfRaster.width);
  const height = Math.min(canvasRaster.rows, pdfRaster.rows);
  const canvasMask = inkMask(canvasRaster, width, height);
  const pdfMask = inkMask(pdfRaster, width, height);
  const canvasWide = dilate(canvasMask, width, height, 1);
  const pdfWide = dilate(pdfMask, width, height, 1);
  const [canvasHit, canvasInk] = coverage(canvasMask, pdfWide);
  const [pdfHit, pdfInk] = coverage(pdfMask, canvasWide);
  const canvasBox = bbox(canvasMask, width, height);
  const pdfBox = bbox(pdfMask, width, height);
  const maxBoxDelta = Math.max(...canvasBox.map((edge, index) => Math.abs(edge - pdfBox[index])));
  const darkness = (raster: Raster) => {
    let total = 0;
    for (let y = 0; y < height; y++) {
      for (let x = 0; x < width; x++) {
        const [r, g, b] = raster.at(x, y);
        total += 255 - Math.min(r, g, b);
      }
    }
    return total;
  };
  const darknessRatio = darkness(canvasRaster) / Math.max(darkness(pdfRaster), 1);
  return {
    width,
    height,
    canvasCoverage: canvasHit / Math.max(canvasInk, 1),
    pdfCoverage: pdfHit / Math.max(pdfInk, 1),
    areaRatio: canvasInk / Math.max(pdfInk, 1),
    darknessRatio,
    maxBoxDelta,
    canvasInk,
    pdfInk,
    canvasBox,
    pdfBox,
  };
}
