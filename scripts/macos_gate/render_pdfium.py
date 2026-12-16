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


def downsample4(rgb):
    """Exact 4x4 box filter (600 dpi -> 150 dpi), matching windows_gate."""
    height, width, _ = rgb.shape
    out_h, out_w = height // 4, width // 4
    crop = rgb[: out_h * 4, : out_w * 4, :].astype(np.uint32)
    return ((crop.reshape(out_h, 4, out_w, 4, 3).sum(axis=(1, 3)) + 8) // 16).astype(
        np.uint8
    )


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


def render_pdf(pdfium, pdf_path, outdir, stem, side):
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
    native_outdir = base / "pdfium150"
    pdfkit_outdir = base / "raster150"
    native_outdir.mkdir(exist_ok=True)
    pdfkit_outdir.mkdir(exist_ok=True)

    pdfium = load_pdfium(resolve_pdfium_library())
    pdfium.FPDF_InitLibrary()
    all_rows = []
    errors = []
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
