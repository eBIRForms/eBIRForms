//! Memory bounds for banded rasterization at printer resolution.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use bir_sheet::raster::PageRasterizer;
use bir_sheet::{IDENTITY_MATRIX, Op, PAPER_HEIGHT_PT, PAPER_WIDTH_PT, PageOps};
use serde_json::json;

const WHITE_256_PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAQAAAAEACAYAAABccqhmAAACWUlEQVR42u3UMQEAAAzCMPybBgNzsERCj6bAW5EADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwAMADAAwAAAAwADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAwAMADAAAADAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMADAAwAMAAAAMALgPmUDvF0QYlBwAAAABJRU5ErkJggg==";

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

fn memory_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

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
    for row in 0..8 {
        let y = -180.0 + row as f64 * 113.0;
        ops.push(op(json!({
            "type": "path",
            "d": format!(
                "M -30.0 {y} C 140.0 {} 310.0 {} 625.0 {} C 420.0 {} 240.0 {} -30.0 {} Z",
                y + 240.0,
                y - 160.0,
                y + 520.0,
                y + 760.0,
                y + 300.0,
                y + 940.0,
            ),
            "fill": "none", "stroke": "#000000", "stroke_width": 0.8,
            "fill_rule": "nonzero", "matrix": IDENTITY_MATRIX,
        })));
    }
    PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops,
    }
}

fn measure_peak<T>(work: impl FnOnce() -> T) -> (usize, T) {
    let before = CURRENT.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    let result = work();
    let peak = PEAK.load(Ordering::Relaxed);
    (peak.saturating_sub(before), result)
}

fn measure_band(rasterizer: &mut PageRasterizer<'_>, y0: u32, rows: u32) -> usize {
    let (peak, image) = measure_peak(|| rasterizer.rasterize_band(y0, y0 + rows).expect("band"));
    drop(image);
    peak
}

#[test]
fn page_rasterizer_memory_is_band_proportional_after_fixed_setup() {
    let _serial = memory_test_lock();
    let page = dense_page();
    let (constructor_peak, mut rasterizer) =
        measure_peak(|| PageRasterizer::new(&page, 600.0).expect("page rasterizer"));
    assert!(
        constructor_peak < 16 * 1024,
        "the borrowed PageRasterizer constructor must not clone the page or image bytes: {constructor_peak}"
    );

    let height_px = rasterizer.height_px();
    let width_row_bytes = rasterizer.width_px() as usize * 4;
    assert_eq!(height_px, (PAPER_HEIGHT_PT * 600.0 / 72.0).ceil() as u32);

    // Warm thread-local and font-loader state once; the measured cost below is
    // the repeatable cost of each new band-sized scene, not process startup.
    let warm_rows = 32;
    drop(
        rasterizer
            .rasterize_band(0, warm_rows)
            .expect("warm-up band"),
    );

    let mut peaks = Vec::new();
    for rows in [32, 64, 128] {
        let y0 = 1024;
        peaks.push((rows, measure_band(&mut rasterizer, y0, rows)));
    }
    let deep_y0 = height_px / 2 - 32;
    let deep_64 = measure_band(&mut rasterizer, deep_y0, 64);

    eprintln!(
        "raster memory bytes: constructor={constructor_peak} rows32={} rows64={} rows128={} deep64={deep_64}",
        peaks[0].1, peaks[1].1, peaks[2].1
    );
    for (rows, peak) in peaks.iter().copied() {
        let output_bytes = rows as usize * width_row_bytes;
        // The band pixmap/context scale with rows. Font loading, glyph layout
        // for page-wide text, and flattening page-spanning vectors are fixed
        // work repeated for each band; they are not band-height proportional.
        let limit = 6 * 1024 * 1024 + output_bytes * 2;
        assert!(
            peak < limit,
            "{rows}-row band peak {peak}, output {output_bytes}, limit {limit}"
        );
    }
    let deep_output_bytes = 64 * width_row_bytes;
    let deep_limit = 6 * 1024 * 1024 + deep_output_bytes * 2;
    assert!(
        deep_64 < deep_limit,
        "deep 64-row band peak {deep_64}, output {deep_output_bytes}, limit {deep_limit}"
    );
}

#[test]
fn page_images_decode_once_in_the_constructor_not_per_band() {
    let _serial = memory_test_lock();
    let image_op = |y: f64| {
        op(json!({
            "type": "image", "href": WHITE_256_PNG, "x": 20.0, "y": y, "w": 40.0, "h": 40.0,
            "matrix": IDENTITY_MATRIX,
        }))
    };
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![image_op(0.0), image_op(500.0), image_op(700.0)],
    };
    let (constructor_peak, mut rasterizer) =
        measure_peak(|| PageRasterizer::new(&page, 72.0).expect("page rasterizer"));
    assert!(
        constructor_peak >= 256 * 256 * 4,
        "the constructor retains one decoded 256x256 RGBA image: {constructor_peak}"
    );
    assert!(
        constructor_peak < 3 * 256 * 256 * 4,
        "repeated uses of one href share the same decoded image: {constructor_peak}"
    );

    // At 72 dpi an eight-row band output is under 20 KiB. If the 256x256
    // source were decoded again for that band, the peak would be hundreds of
    // KiB even though the constructor already owns the decoded pixmap.
    drop(rasterizer.rasterize_band(0, 8).expect("warm-up band"));
    let band_peak = measure_band(&mut rasterizer, 0, 8);
    assert!(
        band_peak < 192 * 1024,
        "band peak {band_peak} must not include another full image decode"
    );
}
