//! Memory bounds for banded rasterization at printer resolution.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use bir_sheet::raster::rasterize_page_band;
use bir_sheet::{IDENTITY_MATRIX, Op, PAPER_HEIGHT_PT, PAPER_WIDTH_PT, PageOps};
use serde_json::json;

struct PeakAllocator;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for PeakAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            let current = CURRENT.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
            PEAK.fetch_max(current, Ordering::Relaxed);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        CURRENT.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(pointer, layout) };
    }
}

#[global_allocator]
static ALLOCATOR: PeakAllocator = PeakAllocator;

fn op(value: serde_json::Value) -> Op {
    serde_json::from_value(value).expect("op")
}

fn dense_page() -> PageOps {
    let mut ops = Vec::new();
    for row in 0..80 {
        let y = 8.0 + row as f64 * 10.31;
        ops.push(op(json!({
            "type": "text", "face": "Arimo", "size": 7.9,
            "weight": 400, "italic": false, "x": 30.17, "box_x": 30.17, "box_y": y - 8.0, "anchor_y": y,
            "anchor": "baseline", "pivot": [0.0, 0.0], "w": 500.0, "h": 9.0,
            "align": "left", "matrix": IDENTITY_MATRIX,
            "spacing": {"letter": 0.0, "word": 0.0},
            "line_height": 9.5, "wrap": false, "clip": false, "colour": "#000000",
            "text": "QUARTERLY ALPHANUMERIC TAXABLE 0123456789 ●",
        })));
        ops.push(op(json!({
            "type": "path", "d": "M 20.31 805.73 L 520.31 805.73 L 520.31 806.10 L 20.31 806.10 Z",
            "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
            "fill_rule": "nonzero", "matrix": IDENTITY_MATRIX,
        })));
    }
    PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops,
    }
}

fn measure_band(page: &PageOps, y0: u32, y1: u32) -> usize {
    let before = CURRENT.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    let image = rasterize_page_band(page, 600.0, y0, y1).expect("band");
    let peak = PEAK.load(Ordering::Relaxed);
    drop(image);
    peak.saturating_sub(before)
}

#[test]
fn band_peak_allocation_is_bounded_by_band_size() {
    let page = dense_page();
    let height_px = (PAPER_HEIGHT_PT * 600.0 / 72.0).ceil() as u32;
    let band_rows = 64;
    let deep_y0 = height_px / 2 - band_rows / 2;
    let first = measure_band(&page, 0, band_rows);
    let deep = measure_band(&page, deep_y0, deep_y0 + band_rows);
    eprintln!("raster band peak bytes: first={first} deep={deep}");
    const BAND_PEAK_LIMIT_BYTES: usize = 8 * 1024 * 1024;
    assert!(first < BAND_PEAK_LIMIT_BYTES, "first band peak {first}");
    assert!(deep < BAND_PEAK_LIMIT_BYTES, "deep band peak {deep}");
}
