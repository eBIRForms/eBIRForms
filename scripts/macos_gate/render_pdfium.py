#!/usr/bin/env python3
"""Render both native PDFs and PDFKit-printed PDFs via pinned pdfium (600 dpi -> 150 dpi).

Writes:
  - ``pdfium150/<stem>-page-NN.png`` (reference: native bir-sheet PDF)
  - ``raster150/<stem>-page-NN.png`` (candidate: PDFKit NSPrintSaveJob PDF)
  - ``pdfium150-manifest.json`` (page metrics and any render/geometry errors)

Keeping the directory names ``pdfium150`` and ``raster150`` allows
``scripts/windows_gate/compare_gate.py`` to compare both sides directly without
duplicating the shift, pixel-diff, or wrong-page/wrong-form control logic.
"""

import ctypes
import json
import math
import os
import sys
import time
from pathlib import Path

import numpy as np
from PIL import Image

DPI = 600.0
A4_WIDTH_PT = 595.28
A4_HEIGHT_PT = 841.89
A4_TOLERANCE_PT = 1.5
# Tight bounds around the macos-15 Generic Printer baseline measured on GitHub
# Actions run 49914156242 (x = +0.125 pt, top_gap = -11.250 pt across all 3 shards).
MAX_PROBE_X_PT = 2.0
MAX_PROBE_TOP_GAP_PT = 15.0


def downsample4(rgb):
    """Exact 4x4 box filter (600 dpi -> 150 dpi), matching windows_gate."""
    height, width, _ = rgb.shape
    out_h, out_w = height // 4, width // 4
    crop = rgb[: out_h * 4, : out_w * 4, :].astype(np.uint32)
    return ((crop.reshape(out_h, 4, out_w, 4, 3).sum(axis=(1, 3)) + 8) // 16).astype(
        np.uint8
    )


def extract_machine_placement(
    manifest,
    tolerance_pt=0.05,
    max_x_pt=MAX_PROBE_X_PT,
    max_top_gap_pt=MAX_PROBE_TOP_GAP_PT,
):
    """Read the single machine-wide PDFKit (x_pt, top_gap_pt) placement from manifest pages.

    Fails closed if:
      - ``pages`` is empty or any page omits ``pdfkit_x_pt`` / ``pdfkit_top_gap_pt``,
      - any value is non-finite or exceeds ``(max_x_pt, max_top_gap_pt)``, or
      - total min-to-max spread across all pages exceeds ``tolerance_pt`` on either axis.
    """
    pages = manifest.get("pages")
    if not pages:
        raise RuntimeError("manifest has no pages; cannot determine machine PDFKit placement")
    xs = []
    ys = []
    for index, page in enumerate(pages):
        if "pdfkit_x_pt" not in page or "pdfkit_top_gap_pt" not in page:
            raise RuntimeError(
                f"manifest page {index} ({page.get('stem', '?')}) is missing pdfkit_x_pt/pdfkit_top_gap_pt"
            )
        x = float(page["pdfkit_x_pt"])
        y = float(page["pdfkit_top_gap_pt"])
        if not (math.isfinite(x) and math.isfinite(y)):
            raise RuntimeError(f"manifest page {index} has non-finite PDFKit placement ({x}, {y})")
        if abs(x) > max_x_pt or abs(y) > max_top_gap_pt:
            raise RuntimeError(
                f"machine PDFKit placement ({x:.3f}, {y:.3f}) pt exceeds documented Generic Printer bounds (|x| <= {max_x_pt:.2f}, |top_gap| <= {max_top_gap_pt:.2f} pt)"
            )
        xs.append(x)
        ys.append(y)
    if (max(xs) - min(xs)) > tolerance_pt or (max(ys) - min(ys)) > tolerance_pt:
        raise RuntimeError(
            f"inconsistent machine PDFKit placement across shards: x in [{min(xs):.3f}, {max(xs):.3f}], top_gap in [{min(ys):.3f}, {max(ys):.3f}] pt (spread > {tolerance_pt:.2f} pt)"
        )
    return (xs[0], ys[0])


def align_pdfkit_bitmap(rgb, x_pt, top_gap_pt, target_w, target_h, dpi=DPI):
    """Undo the single machine-wide PDFKit ``imageablePageBounds`` translation at 600 dpi.

    In PDFKit output, a sheet placed at ``(x_pt, top_gap_pt)`` appears shifted right by
    ``x_pt`` and down by ``top_gap_pt`` (negative ``top_gap_pt`` means shifted up, as on
    macOS Generic Printer where ``top_gap_pt == -11.25 pt``). Shifting by
    ``(-round(x_pt * dpi / 72), -round(top_gap_pt * dpi / 72))`` onto a white canvas sized
    to the native A4 600-dpi dimensions aligns the printed sheet back to the native frame
    and removes Quartz's integer-point width rounding (595 vs 595.28 pt).
    """
    src_h, src_w, _ = rgb.shape
    shift_x = -int(round(x_pt * dpi / 72.0))
    shift_y = -int(round(top_gap_pt * dpi / 72.0))
    canvas = np.full((target_h, target_w, 3), 255, dtype=np.uint8)

    src_x0 = max(0, -shift_x)
    dst_x0 = max(0, shift_x)
    copy_w = min(src_w - src_x0, target_w - dst_x0)

    src_y0 = max(0, -shift_y)
    dst_y0 = max(0, shift_y)
    copy_h = min(src_h - src_y0, target_h - dst_y0)

    if copy_w > 0 and copy_h > 0:
        canvas[dst_y0 : dst_y0 + copy_h, dst_x0 : dst_x0 + copy_w, :] = rgb[
            src_y0 : src_y0 + copy_h, src_x0 : src_x0 + copy_w, :
        ]
    return canvas


def check_page_a4_pt(width_pt, height_pt, tolerance_pt=A4_TOLERANCE_PT):
    """Return True if (width_pt, height_pt) is portrait or landscape A4 within tolerance."""
    portrait = (
        abs(width_pt - A4_WIDTH_PT) <= tolerance_pt
        and abs(height_pt - A4_HEIGHT_PT) <= tolerance_pt
    )
    landscape = (
        abs(width_pt - A4_HEIGHT_PT) <= tolerance_pt
        and abs(height_pt - A4_WIDTH_PT) <= tolerance_pt
    )
    return portrait or landscape


def resolve_pdfium_library(env=None):
    """Resolve the pdfium shared library path from PDFIUM_LIB or PDFIUM_DLL."""
    env = os.environ if env is None else env
    return env.get("PDFIUM_LIB") or env.get("PDFIUM_DLL") or ""


def load_pdfium(lib_path):
    """Load libpdfium.dylib (macOS/POSIX) or pdfium.dll (Windows) and configure ctypes."""
    if not lib_path:
        raise RuntimeError("PDFIUM_LIB (or PDFIUM_DLL) is not set")
    pdfium = ctypes.WinDLL(lib_path) if os.name == "nt" else ctypes.CDLL(lib_path)
    pdfium.FPDF_LoadDocument.argtypes = [ctypes.c_char_p, ctypes.c_char_p]
    pdfium.FPDF_LoadDocument.restype = ctypes.c_void_p
    pdfium.FPDF_GetPageCount.argtypes = [ctypes.c_void_p]
    pdfium.FPDF_GetPageCount.restype = ctypes.c_int
    pdfium.FPDF_GetPageSizeByIndex.argtypes = [
        ctypes.c_void_p,
        ctypes.c_int,
        ctypes.POINTER(ctypes.c_double),
        ctypes.POINTER(ctypes.c_double),
    ]
    pdfium.FPDF_GetPageSizeByIndex.restype = ctypes.c_int
    pdfium.FPDF_LoadPage.argtypes = [ctypes.c_void_p, ctypes.c_int]
    pdfium.FPDF_LoadPage.restype = ctypes.c_void_p
    pdfium.FPDF_ClosePage.argtypes = [ctypes.c_void_p]
    pdfium.FPDF_CloseDocument.argtypes = [ctypes.c_void_p]
    pdfium.FPDFBitmap_CreateEx.argtypes = [
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_void_p,
        ctypes.c_int,
    ]
    pdfium.FPDFBitmap_CreateEx.restype = ctypes.c_void_p
    pdfium.FPDFBitmap_FillRect.argtypes = [
        ctypes.c_void_p,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_ulong,
    ]
    pdfium.FPDFBitmap_Destroy.argtypes = [ctypes.c_void_p]
    pdfium.FPDF_RenderPageBitmap.argtypes = [
        ctypes.c_void_p,
        ctypes.c_void_p,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
        ctypes.c_int,
    ]
    return pdfium


def render_pdf(
    pdfium,
    pdf_path,
    outdir,
    stem,
    side,
    machine_placement_pt=(0.0, 0.0),
    native_sizes600=None,
):
    pdf_path = Path(pdf_path)
    outdir = Path(outdir)
    outdir.mkdir(parents=True, exist_ok=True)
    doc = pdfium.FPDF_LoadDocument(str(pdf_path).encode("utf-8"), None)
    if not doc:
        raise RuntimeError(f"FPDF_LoadDocument failed ({side}): {pdf_path}")
    try:
        count = pdfium.FPDF_GetPageCount(doc)
        rows = []
        for index in range(count):
            pw = ctypes.c_double()
            ph = ctypes.c_double()
            if not pdfium.FPDF_GetPageSizeByIndex(
                doc, index, ctypes.byref(pw), ctypes.byref(ph)
            ):
                raise RuntimeError(
                    f"FPDF_GetPageSizeByIndex failed ({side}) page {index + 1}"
                )
            if not check_page_a4_pt(pw.value, ph.value):
                raise RuntimeError(
                    f"non-A4 page ({side}) page {index + 1}: {pw.value:.2f}x{ph.value:.2f} pt"
                )
            w = math.ceil(pw.value * DPI / 72.0)
            h = math.ceil(ph.value * DPI / 72.0)
            page = pdfium.FPDF_LoadPage(doc, index)
            if not page:
                raise RuntimeError(f"FPDF_LoadPage failed ({side}) page {index + 1}")
            stride = w * 4
            buf = (ctypes.c_ubyte * (stride * h))()
            bitmap = pdfium.FPDFBitmap_CreateEx(w, h, 4, buf, stride)
            if not bitmap:
                pdfium.FPDF_ClosePage(page)
                raise RuntimeError(f"FPDFBitmap_CreateEx failed ({side})")
            pdfium.FPDFBitmap_FillRect(bitmap, 0, 0, w, h, 0xFFFFFFFF)
            start = time.perf_counter()
            pdfium.FPDF_RenderPageBitmap(bitmap, page, 0, 0, w, h, 0, 0x01)
            ms = (time.perf_counter() - start) * 1000.0
            arr = np.frombuffer(buf, dtype=np.uint8).reshape(h, w, 4)
            rgb = np.ascontiguousarray(arr[:, :, :3][:, :, ::-1])
            if side == "pdfkit":
                target_w, target_h = (
                    native_sizes600.get((stem, index + 1), (w, h))
                    if native_sizes600 is not None
                    else (w, h)
                )
                rgb = align_pdfkit_bitmap(
                    rgb,
                    machine_placement_pt[0],
                    machine_placement_pt[1],
                    target_w,
                    target_h,
                    dpi=DPI,
                )
            small = downsample4(rgb)
            name = f"{stem}-page-{index + 1:02d}.png"
            Image.fromarray(small).save(outdir / name)
            rows.append(
                {
                    "stem": stem,
                    "side": side,
                    "page": index + 1,
                    "file": name,
                    "width600": w,
                    "height600": h,
                    "width150": int(small.shape[1]),
                    "height150": int(small.shape[0]),
                    "pdfium_ms": round(ms, 3),
                    "width_pt": pw.value,
                    "height_pt": ph.value,
                }
            )
            pdfium.FPDFBitmap_Destroy(bitmap)
            pdfium.FPDF_ClosePage(page)
        return rows
    finally:
        pdfium.FPDF_CloseDocument(doc)


def main():
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if len(sys.argv) != 2:
        print("usage: render_pdfium.py GATE_OUT_DIR", file=sys.stderr)
        return 2
    base = Path(sys.argv[1])
    manifest = json.loads((base / "windows-gate-manifest.json").read_text(encoding="utf-8"))
    machine_placement_pt = extract_machine_placement(manifest)
    print(
        f"machine PDFKit placement: x={machine_placement_pt[0]:.3f} pt, top_gap={machine_placement_pt[1]:.3f} pt",
        flush=True,
    )
    native_outdir = base / "pdfium150"
    pdfkit_outdir = base / "raster150"
    native_outdir.mkdir(exist_ok=True)
    pdfkit_outdir.mkdir(exist_ok=True)

    pdfium = load_pdfium(resolve_pdfium_library())
    pdfium.FPDF_InitLibrary()
    all_rows = []
    errors = []
    native_sizes600 = {}
    try:
        for sample in manifest["samples"]:
            stem = sample["stem"]
            if sample.get("pdf_file"):
                try:
                    rows = render_pdf(
                        pdfium,
                        base / "native-pdfs" / sample["pdf_file"],
                        native_outdir,
                        stem,
                        "native",
                    )
                    for row in rows:
                        native_sizes600[(stem, row["page"])] = (
                            row["width600"],
                            row["height600"],
                        )
                    all_rows.extend(rows)
                except Exception as exc:
                    errors.append({"stem": stem, "side": "native", "error": str(exc)})
                    print("pdfium ERROR native", stem, exc, flush=True)
            if sample.get("pdfkit_file"):
                try:
                    rows = render_pdf(
                        pdfium,
                        base / "pdfkit-pdfs" / sample["pdfkit_file"],
                        pdfkit_outdir,
                        stem,
                        "pdfkit",
                        machine_placement_pt=machine_placement_pt,
                        native_sizes600=native_sizes600,
                    )
                    all_rows.extend(rows)
                except Exception as exc:
                    errors.append({"stem": stem, "side": "pdfkit", "error": str(exc)})
                    print("pdfium ERROR pdfkit", stem, exc, flush=True)
            else:
                errors.append(
                    {"stem": stem, "side": "pdfkit", "error": "missing pdfkit_file in manifest"}
                )
            print("pdfium", stem, "done", flush=True)
    finally:
        pdfium.FPDF_DestroyLibrary()

    (base / "pdfium150-manifest.json").write_text(
        json.dumps(
            {
                "dpi": 600,
                "normalized_dpi": 150,
                "machine_x_pt": machine_placement_pt[0],
                "machine_top_gap_pt": machine_placement_pt[1],
                "pages": all_rows,
                "errors": errors,
            },
            indent=2,
        ),
        encoding="utf-8",
    )
    print("done pages", len(all_rows), "errors", len(errors))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
