//! Windows printing through the print system's device context.
//!
//! The public seam is [`print_to`]: it takes `bir-sheet` page operations and a printer name, so tests and the
//! preview command call the same path the print dialog fronts. This module owns the DEVMODE paper rule, the spooler
//! job, hard-margin placement, lane-C band rasterization and `StretchDIBits` writes; it does not use WebView2.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::GlobalFree;
use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDCW, DEVMODEW, DIB_RGB_COLORS, DM_COLLATE,
    DM_COPIES, DM_ORIENTATION, DM_OUT_BUFFER, DM_PAPERLENGTH, DM_PAPERSIZE, DM_PAPERWIDTH,
    DMCOLLATE_TRUE, DMORIENT_PORTRAIT, DMPAPER_A4, DMPAPER_FOLIO, DMPAPER_LEGAL, DMPAPER_LETTER,
    DMPAPER_USER, DeleteDC, GetDeviceCaps, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT,
    PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, SRCCOPY, StretchDIBits, VERTRES,
};
use windows::Win32::Graphics::Printing::{
    ClosePrinter, DocumentPropertiesW, OpenPrinterW, PRINTER_HANDLE,
};
use windows::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::UI::Controls::Dialogs::{
    DEVNAMES, PD_NOCURRENTPAGE, PD_NOSELECTION, PD_PAGENUMS, PD_RESULT_PRINT,
    PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGEXW, PRINTPAGERANGE, PrintDlgExW, START_PAGE_GENERAL,
};
use windows::Win32::UI::WindowsAndMessaging::{GetLastActivePopup, IsWindowVisible};
use windows::core::{HSTRING, PCWSTR, w};

use bir_sheet::raster::PageRasterizer;
use bir_sheet::{PageOps, SAFETY_PT};

/// A cooperative cancellation handle shared with the printing thread.
#[derive(Clone, Debug, Default)]
pub struct PrintCancel {
    stop: Arc<AtomicBool>,
}

impl PrintCancel {
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// How a document is printed. `devmode` is normally the dialog's copy; tests leave it empty and this module asks
/// the driver for its default DEVMODE, then applies the committed sheet's page size to that copy.
#[derive(Clone)]
pub struct PrintSettings {
    pub job_name: String,
    pub copies: u32,
    pub collate: bool,
    /// One-based inclusive page ranges. Empty means every page.
    pub page_ranges: Vec<(u32, u32)>,
    /// Raw DEVMODEW bytes, including driver-private bytes. Empty means the printer default.
    pub devmode: Vec<u8>,
    /// The output file a print-to-file driver is given through DOCINFOW (`None` means the driver may prompt).
    pub output: Option<PathBuf>,
    pub cancel: PrintCancel,
}

impl Default for PrintSettings {
    fn default() -> Self {
        Self {
            job_name: "eBIRForms".to_owned(),
            copies: 1,
            collate: true,
            page_ranges: Vec::new(),
            devmode: Vec::new(),
            output: None,
            cancel: PrintCancel::default(),
        }
    }
}

/// What a completed spooler job measured.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintReport {
    pub printer: String,
    pub pages: u32,
    pub bands: u32,
    pub dpi_x: u32,
    pub dpi_y: u32,
    pub physical_width: i32,
    pub physical_height: i32,
    pub printable_width: i32,
    pub printable_height: i32,
    pub offset_x: i32,
    pub offset_y: i32,
    pub placements: Vec<Placement>,
}

/// How a print job ended. Cancellation is a normal outcome, not a spooler failure.
#[derive(Clone, Debug, PartialEq)]
pub enum PrintOutcome {
    /// The complete document was handed to the spooler.
    Printed(PrintReport),
    /// The person cancelled the dialog or the print, or the preview that owned it went away.
    Cancelled,
}

/// Where one raster page lands, in printer-device pixels relative to the printable origin.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub scale: f64,
}

/// The printer's paper and printable area, in device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrinterMetrics {
    pub dpi_x: u32,
    pub dpi_y: u32,
    pub physical_width: i32,
    pub physical_height: i32,
    pub printable_width: i32,
    pub printable_height: i32,
    pub offset_x: i32,
    pub offset_y: i32,
}

fn cap(dc: HDC, index: windows::Win32::Graphics::Gdi::GET_DEVICE_CAPS_INDEX) -> i32 {
    // SAFETY: a live printer DC; the query has no side effect.
    unsafe { GetDeviceCaps(Some(dc), index) }
}

fn metrics(dc: HDC) -> PrinterMetrics {
    PrinterMetrics {
        dpi_x: cap(dc, LOGPIXELSX).max(1) as u32,
        dpi_y: cap(dc, LOGPIXELSY).max(1) as u32,
        physical_width: cap(dc, PHYSICALWIDTH),
        physical_height: cap(dc, PHYSICALHEIGHT),
        printable_width: cap(dc, HORZRES),
        printable_height: cap(dc, VERTRES),
        offset_x: cap(dc, PHYSICALOFFSETX),
        offset_y: cap(dc, PHYSICALOFFSETY),
    }
}

/// One page's dimensions at the device resolution, in device pixels. A printer with non-square
/// resolution scales each axis independently; no raster is resampled afterward.
#[cfg(test)]
fn page_dimensions_xy_px(page: &PageOps, dpi_x: f64, dpi_y: f64) -> (u32, u32) {
    (
        (page.size_pt[0] * dpi_x / 72.0).ceil().max(1.0) as u32,
        (page.size_pt[1] * dpi_y / 72.0).ceil().max(1.0) as u32,
    )
}

/// The page's placement in printer-device pixels relative to the printable origin. At scale 1.0 the physical paper
/// edge is the negative hard-margin offset. If the hard margins would cut into the sheet contract's safety-inset
/// content box, the whole page is rasterized smaller (never post-raster scaled) and centred on the physical page.
pub(crate) fn placement_for(
    metrics: PrinterMetrics,
    page: &PageOps,
    dpi_x: f64,
    dpi_y: f64,
) -> Placement {
    let scale_x = dpi_x / 72.0;
    let scale_y = dpi_y / 72.0;
    let content_width = ((page.size_pt[0] - 2.0 * SAFETY_PT).max(1.0) * scale_x).max(1.0);
    let content_height = ((page.size_pt[1] - 2.0 * SAFETY_PT).max(1.0) * scale_y).max(1.0);
    let page_width = (page.size_pt[0] * scale_x).max(1.0);
    let page_height = (page.size_pt[1] * scale_y).max(1.0);
    let content_fits = f64::from(metrics.printable_width) >= content_width
        && f64::from(metrics.printable_height) >= content_height;
    let scale = if content_fits {
        1.0
    } else {
        (f64::from(metrics.printable_width) / page_width)
            .min(f64::from(metrics.printable_height) / page_height)
            .min(1.0)
    };
    let width = (page_width * scale).ceil().max(1.0) as i32;
    let height = (page_height * scale).ceil().max(1.0) as i32;
    let (x, y) = if scale < 1.0 {
        (
            ((metrics.physical_width - width) as f64 / 2.0).floor() as i32 - metrics.offset_x,
            ((metrics.physical_height - height) as f64 / 2.0).floor() as i32 - metrics.offset_y,
        )
    } else {
        (-metrics.offset_x, -metrics.offset_y)
    };
    Placement {
        x,
        y,
        width,
        height,
        scale,
    }
}

/// The zero-based page indexes in emission order. When the driver does not carry copies in its DEVMODE, the app
/// repeats them here: collated copies are document-major, uncollated copies page-major. Range ends beyond the
/// document are clamped; empty, reversed, zero-based or wholly outside ranges are invalid input.
pub(crate) fn emission_order(
    pages: usize,
    ranges: &[(u32, u32)],
    copies: u32,
    collate: bool,
    driver_carries_copies: bool,
) -> Result<Vec<usize>, String> {
    if pages == 0 {
        return Err("There are no pages to print.".to_owned());
    }
    let mut selected = Vec::new();
    if ranges.is_empty() {
        selected.extend(0..pages);
    } else {
        for &(from, to) in ranges {
            if from == 0 || to == 0 || from > to || from as usize > pages {
                return Err(format!(
                    "The page range {from}-{to} is outside the document's {pages} pages."
                ));
            }
            let from = from as usize;
            let to = to.min(pages as u32) as usize;
            for page in from..=to {
                if !selected.contains(&(page - 1)) {
                    selected.push(page - 1);
                }
            }
        }
    }
    let repeats = if driver_carries_copies {
        1
    } else {
        copies.max(1)
    } as usize;
    let mut order = Vec::with_capacity(selected.len() * repeats);
    if collate {
        for _ in 0..repeats {
            order.extend(selected.iter().copied());
        }
    } else {
        for page in selected {
            for _ in 0..repeats {
                order.push(page);
            }
        }
    }
    Ok(order)
}

struct PrinterDc(HDC);

impl Drop for PrinterDc {
    fn drop(&mut self) {
        // SAFETY: the DC this job created, released once.
        unsafe {
            let _ = DeleteDC(self.0);
        }
    }
}

fn create_dc(printer: &str, devmode: &[u8]) -> Result<PrinterDc, String> {
    let name = HSTRING::from(printer);
    let devmode = (!devmode.is_empty()).then_some(devmode.as_ptr() as *const DEVMODEW);
    // SAFETY: valid strings; a DEVMODE buffer that outlives the call. The returned DC is owned by PrinterDc.
    let dc = unsafe { CreateDCW(w!("WINSPOOL"), &name, PCWSTR::null(), devmode) };
    if dc.is_invalid() {
        Err(format!("The printer {printer} could not be opened."))
    } else {
        Ok(PrinterDc(dc))
    }
}

/// Reads the printer driver's default DEVMODE without opening its properties dialog.
pub fn default_devmode(printer: &str) -> Result<Vec<u8>, String> {
    struct Handle(PRINTER_HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the printer handle opened below, closed once.
            unsafe {
                let _ = ClosePrinter(self.0);
            }
        }
    }

    let name = HSTRING::from(printer);
    let mut raw = PRINTER_HANDLE::default();
    // SAFETY: writes one handle to `raw`; `name` outlives the call.
    unsafe { OpenPrinterW(&name, &mut raw, None) }
        .map_err(|error| format!("The printer {printer} could not be opened: {error}"))?;
    let handle = Handle(raw);
    // SAFETY: a live printer handle; the first call only asks for the byte count.
    let needed = unsafe { DocumentPropertiesW(None, handle.0, &name, None, None, 0) };
    if needed <= 0 {
        return Err(format!(
            "The printer {printer} did not report its settings."
        ));
    }
    let mut bytes = vec![0u8; needed as usize];
    // SAFETY: `bytes` is `needed` bytes long and outlives the call.
    let answered = unsafe {
        DocumentPropertiesW(
            None,
            handle.0,
            &name,
            Some(bytes.as_mut_ptr() as *mut DEVMODEW),
            None,
            DM_OUT_BUFFER.0,
        )
    };
    if answered < 0 {
        Err(format!("The printer {printer} did not give its settings."))
    } else {
        Ok(bytes)
    }
}

/// Reads copies and collation from a DEVMODE byte copy, but only when its `dmFields` says those
/// members are meaningful. Missing fields fall back to the dialog's copy count and to collated.
pub(crate) fn devmode_copy_settings(devmode: &[u8]) -> (Option<u32>, Option<bool>) {
    if devmode.len() < size_of::<DEVMODEW>() {
        return (None, None);
    }
    // SAFETY: the byte slice is at least one DEVMODEW long and is read without relying on alignment.
    let mode = unsafe { std::ptr::read_unaligned(devmode.as_ptr() as *const DEVMODEW) };
    let copies = if mode.dmFields.contains(DM_COPIES) {
        // SAFETY: the union field is the printer half of a DEVMODE copied from the print system.
        let copies = unsafe { mode.Anonymous1.Anonymous1.dmCopies };
        (copies > 0).then_some(copies as u32)
    } else {
        None
    };
    let collate = if mode.dmFields.contains(DM_COLLATE) {
        Some(mode.dmCollate == DMCOLLATE_TRUE)
    } else {
        None
    };
    (copies, collate)
}

/// The sheet page size in the DEVMODE's tenths of a millimetre.
fn paper_tenths_mm(size_pt: [f64; 2]) -> Result<(i16, i16), String> {
    if !size_pt.iter().all(|size| size.is_finite() && *size > 0.0) {
        return Err("The sheet page size is invalid.".to_owned());
    }
    let tenths = |points: f64| (points * 25.4 * 10.0 / 72.0).round();
    let width = tenths(size_pt[0]);
    let length = tenths(size_pt[1]);
    if width > f64::from(i16::MAX) || length > f64::from(i16::MAX) {
        return Err("The sheet page size is too large for the printer settings.".to_owned());
    }
    Ok((width.max(1.0) as i16, length.max(1.0) as i16))
}

/// The standard paper code for a size in tenths of a millimetre, or `DMPAPER_USER` for a custom sheet.
fn paper_code(width: i16, length: i16) -> i16 {
    let matches =
        |code_w: i16, code_l: i16| (width - code_w).abs() <= 1 && (length - code_l).abs() <= 1;
    if matches(2159, 2794) {
        DMPAPER_LETTER as i16
    } else if matches(2159, 3556) {
        DMPAPER_LEGAL as i16
    } else if matches(2100, 2970) {
        DMPAPER_A4 as i16
    } else if matches(2159, 3302) {
        DMPAPER_FOLIO as i16
    } else {
        DMPAPER_USER as i16
    }
}

/// Applies the committed sheet's page size to a DEVMODE copy, in portrait orientation. Today's WebView2 print
/// path creates its print settings with A4 width/height and portrait orientation after the system dialog returns;
/// the committed sheets are A4, so native printing reproduces that measurement without hard-coding the size here.
/// The driver-private bytes after the DEVMODE header are preserved byte for byte.
pub fn force_page_size(mut devmode: Vec<u8>, size_pt: [f64; 2]) -> Result<Vec<u8>, String> {
    if devmode.len() < size_of::<DEVMODEW>() {
        return Err("The printer settings are incomplete.".to_owned());
    }
    let (width, length) = paper_tenths_mm(size_pt)?;
    let ptr = devmode.as_mut_ptr() as *mut DEVMODEW;
    // SAFETY: the buffer is at least one DEVMODEW long. It is read and written as unaligned bytes because the
    // allocation is a byte vector; driver-private bytes outside the header are not touched.
    unsafe {
        let mut mode = std::ptr::read_unaligned(ptr);
        mode.Anonymous1.Anonymous1.dmOrientation = DMORIENT_PORTRAIT as i16;
        mode.Anonymous1.Anonymous1.dmPaperSize = paper_code(width, length);
        mode.Anonymous1.Anonymous1.dmPaperWidth = width;
        mode.Anonymous1.Anonymous1.dmPaperLength = length;
        mode.dmFields |= DM_ORIENTATION | DM_PAPERSIZE | DM_PAPERWIDTH | DM_PAPERLENGTH;
        std::ptr::write_unaligned(ptr, mode);
    }
    Ok(devmode)
}

fn settings_devmode(
    settings: &PrintSettings,
    printer: &str,
    size_pt: [f64; 2],
) -> Result<Vec<u8>, String> {
    let base = if settings.devmode.is_empty() {
        default_devmode(printer)?
    } else {
        settings.devmode.clone()
    };
    force_page_size(base, size_pt)
}

/// Write one contract page through lane-C raster bands. `Placement` is at device resolution, so a band lands at
/// the paper edge plus its whole-page device row; no DPI or fit scaling is applied after rasterization.
fn device_band_destination(placement: &Placement, band_y0_px: u32) -> (i32, i32) {
    (placement.x, placement.y + band_y0_px as i32)
}

enum PageWriteError {
    Cancelled,
    Failed(String),
}

fn write_page(
    dc: HDC,
    page: &PageOps,
    dpi_x: f64,
    dpi_y: f64,
    placement: &Placement,
    cancel: &PrintCancel,
) -> Result<u32, PageWriteError> {
    const BAND_ROWS: u32 = 64;
    let width = placement.width as u32;
    let height = placement.height as u32;
    let mut rasterizer = PageRasterizer::new_xy(page, dpi_x, dpi_y).map_err(|error| {
        PageWriteError::Failed(format!("The page could not be rasterized: {error}"))
    })?;
    if rasterizer.width_px() != width || rasterizer.height_px() != height {
        return Err(PageWriteError::Failed(
            "The raster page does not match the printer placement.".to_owned(),
        ));
    }
    let mut bands = 0;
    let mut y = 0u32;
    while y < height {
        if cancel.cancelled() {
            return Err(PageWriteError::Cancelled);
        }
        let rows = BAND_ROWS.min(height - y);
        let image = rasterizer.rasterize_band(y, y + rows).map_err(|error| {
            PageWriteError::Failed(format!("A page band could not be rasterized: {error}"))
        })?;
        if image.width_px != width || image.height_px != rows || image.band_y0_px != y {
            return Err(PageWriteError::Failed(
                "A raster band does not match the printer page.".to_owned(),
            ));
        }
        let mut band = vec![0u8; image.rgba.len()];
        for (target, source) in band
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(image.rgba.as_chunks::<4>().0.iter())
        {
            target[0] = source[2];
            target[1] = source[1];
            target[2] = source[0];
            target[3] = 255;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(rows as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: rows * width * 4,
                ..Default::default()
            },
            ..Default::default()
        };
        let (dest_x, dest_y) = device_band_destination(placement, image.band_y0_px);
        // SAFETY: `band` holds rows * width 32-bit pixels and outlives the call; `info` describes it as a
        // top-down DIB. The DC is live inside its page.
        let written = unsafe {
            StretchDIBits(
                dc,
                dest_x,
                dest_y,
                width as i32,
                rows as i32,
                0,
                0,
                width as i32,
                rows as i32,
                Some(band.as_ptr() as *const _),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            )
        };
        if written <= 0 {
            return Err(PageWriteError::Failed(
                "The printer did not accept a page band.".to_owned(),
            ));
        }
        bands += 1;
        y += rows;
    }
    Ok(bands)
}

/// The one paper size of a print job. The committed sheets are uniform; a mixed-size job needs printer
/// support this path does not have, so it is refused rather than silently printed on the first size.
pub(crate) fn document_paper_size(pages: &[PageOps]) -> Result<[f64; 2], String> {
    let Some(first) = pages.first() else {
        return Err("There are no pages to print.".to_owned());
    };
    let size = first.size_pt;
    if pages.iter().any(|page| {
        (page.size_pt[0] - size[0]).abs() > 0.1 || (page.size_pt[1] - size[1]).abs() > 0.1
    }) {
        return Err("The sheet pages do not use one paper size.".to_owned());
    }
    Ok(size)
}

/// Prints contract `pages` on `printer`, rasterized band by band at the printer device resolution. This synchronous call is meant for a worker thread; the token in
/// `settings.cancel` is checked before every band, and a cancellation aborts the spooler job.
pub fn print_to(
    printer: &str,
    settings: &PrintSettings,
    pages: &[PageOps],
) -> Result<PrintOutcome, String> {
    let paper_size = document_paper_size(pages)?;
    let devmode = settings_devmode(settings, printer, paper_size)?;
    let dc = create_dc(printer, &devmode)?;
    let metrics = metrics(dc.0);
    let title = HSTRING::from(&settings.job_name);
    let output = settings
        .output
        .as_ref()
        .map(|path| HSTRING::from(path.as_os_str()));
    let mut info = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(title.as_ptr()),
        lpszOutput: output
            .as_ref()
            .map_or(PCWSTR::null(), |path| PCWSTR(path.as_ptr())),
        ..Default::default()
    };
    // A DEVMODE supplied by the dialog/API carries copies only when dmFields says its dmCopies member
    // is meaningful. A driver default DEVMODE is not a dialog copy choice, so direct print_to copies
    // remain app-emitted unless the caller supplied that field.
    let driver_carries_copies =
        !settings.devmode.is_empty() && devmode_copy_settings(&settings.devmode).0.is_some();
    let order = emission_order(
        pages.len(),
        &settings.page_ranges,
        settings.copies,
        settings.collate,
        driver_carries_copies,
    )?;

    struct SpoolJob {
        dc: HDC,
        active: bool,
    }
    impl SpoolJob {
        fn start(dc: HDC, info: &mut DOCINFOW, printer: &str) -> Result<Self, String> {
            // SAFETY: `info` is a valid DOCINFOW for the duration of StartDocW.
            let job = unsafe { StartDocW(dc, info) };
            if job <= 0 {
                return Err(format!("The print job could not start on {printer}."));
            }
            Ok(Self { dc, active: true })
        }
        fn abort(mut self) {
            if self.active {
                self.active = false;
                // SAFETY: aborting the started job once.
                unsafe {
                    let _ = AbortDoc(self.dc);
                }
            }
        }
        fn end(mut self, printer: &str) -> Result<(), String> {
            self.active = false;
            // SAFETY: ending the started job once.
            if unsafe { EndDoc(self.dc) } <= 0 {
                return Err(format!("The print job could not finish on {printer}."));
            }
            Ok(())
        }
    }
    impl Drop for SpoolJob {
        fn drop(&mut self) {
            if self.active {
                self.active = false;
                // SAFETY: aborting an unfinished job so it never leaks on early return.
                unsafe {
                    let _ = AbortDoc(self.dc);
                }
            }
        }
    }

    let spool_job = SpoolJob::start(dc.0, &mut info, printer)?;
    let mut report = PrintReport {
        printer: printer.to_owned(),
        pages: 0,
        bands: 0,
        dpi_x: metrics.dpi_x,
        dpi_y: metrics.dpi_y,
        physical_width: metrics.physical_width,
        physical_height: metrics.physical_height,
        printable_width: metrics.printable_width,
        printable_height: metrics.printable_height,
        offset_x: metrics.offset_x,
        offset_y: metrics.offset_y,
        placements: Vec::new(),
    };
    let raster_dpi_x = f64::from(metrics.dpi_x.max(1));
    let raster_dpi_y = f64::from(metrics.dpi_y.max(1));
    let mut failure: Option<String> = None;
    let mut cancelled = false;
    for index in order {
        if settings.cancel.cancelled() {
            cancelled = true;
            break;
        }
        let page = &pages[index];
        let placement = placement_for(metrics, page, raster_dpi_x, raster_dpi_y);
        let page_dpi_x = raster_dpi_x * placement.scale;
        let page_dpi_y = raster_dpi_y * placement.scale;
        // SAFETY: the DC is inside a started document.
        if unsafe { StartPage(dc.0) } <= 0 {
            failure = Some(format!("A page could not start on {printer}."));
            break;
        }
        match write_page(
            dc.0,
            page,
            page_dpi_x,
            page_dpi_y,
            &placement,
            &settings.cancel,
        ) {
            Ok(bands) => {
                report.bands += bands;
                report.placements.push(placement);
            }
            Err(PageWriteError::Cancelled) => {
                // SAFETY: end the page whose start succeeded before aborting the job.
                unsafe {
                    let _ = EndPage(dc.0);
                }
                cancelled = true;
                break;
            }
            Err(PageWriteError::Failed(error)) => {
                // SAFETY: end the page whose start succeeded before aborting or reporting.
                unsafe {
                    let _ = EndPage(dc.0);
                }
                failure = Some(error);
                break;
            }
        }
        // SAFETY: the DC is inside the page started above.
        if unsafe { EndPage(dc.0) } <= 0 {
            failure = Some(format!("A page could not finish on {printer}."));
            break;
        }
        report.pages += 1;
    }

    if failure.is_none() && !cancelled && settings.cancel.cancelled() {
        cancelled = true;
    }
    if cancelled || failure.is_some() {
        spool_job.abort();
        if cancelled {
            return Ok(PrintOutcome::Cancelled);
        }
        return Err(failure.unwrap_or_else(|| "The print job failed.".to_owned()));
    }

    spool_job.end(printer)?;
    Ok(PrintOutcome::Printed(report))
}

/// What the system print dialog chose.
pub struct DialogChoice {
    pub printer: String,
    pub settings: PrintSettings,
}

fn copy_devmode(handle: HGLOBAL) -> Vec<u8> {
    // SAFETY: a DEVMODE block returned by PrintDlgEx, locked only while copied.
    unsafe {
        let mode = GlobalLock(handle) as *const DEVMODEW;
        if mode.is_null() {
            return Vec::new();
        }
        let head = std::ptr::read_unaligned(mode);
        let bytes = usize::from(head.dmSize) + usize::from(head.dmDriverExtra);
        let mut copy = vec![0u8; bytes];
        std::ptr::copy_nonoverlapping(mode as *const u8, copy.as_mut_ptr(), bytes);
        let _ = GlobalUnlock(handle);
        copy
    }
}

fn device_name(handle: HGLOBAL) -> String {
    // SAFETY: a DEVNAMES block from the dialog; its offsets count UTF-16 units from its start.
    unsafe {
        let names = GlobalLock(handle) as *const DEVNAMES;
        if names.is_null() {
            return String::new();
        }
        let start = (names as *const u16).add((*names).wDeviceOffset as usize);
        let name = PCWSTR(start).to_string().unwrap_or_default();
        let _ = GlobalUnlock(handle);
        name
    }
}

static PRINT_DIALOG_OPEN: AtomicBool = AtomicBool::new(false);

/// Whether the system print dialog is being shown now. The app's semantic proof polls this; it is never set by
/// merely starting the async print call.
pub fn print_dialog_open() -> bool {
    PRINT_DIALOG_OPEN.load(Ordering::Relaxed)
}

/// Watches for the real modal popup `PrintDlgExW` shows over `owner`; a fast dialog failure never sets the proof bit.
fn watch_print_dialog(owner: HWND, done: Arc<AtomicBool>) -> std::thread::JoinHandle<()> {
    let owner = owner.0 as isize;
    std::thread::spawn(move || {
        let owner = HWND(owner as *mut std::ffi::c_void);
        while !done.load(Ordering::Relaxed) {
            // SAFETY: plain window queries on handles owned by this process.
            let popup = unsafe { GetLastActivePopup(owner) };
            let open = popup != owner
                && !popup.is_invalid()
                && unsafe { IsWindowVisible(popup) }.as_bool();
            if open {
                PRINT_DIALOG_OPEN.store(true, Ordering::Relaxed);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    })
}

/// The system print dialog over `owner`, for a document of `pages` pages. `None` means cancelled. The returned
/// settings carry a copy of the dialog's DEVMODE, so the caller can free the dialog handles and print later.
pub fn choose_printer(owner: HWND, pages: u32) -> Result<Option<DialogChoice>, String> {
    let mut ranges = [PRINTPAGERANGE {
        nFromPage: 1,
        nToPage: pages,
    }; 32];
    let mut dialog = PRINTDLGEXW {
        lStructSize: size_of::<PRINTDLGEXW>() as u32,
        hwndOwner: owner,
        Flags: PD_NOSELECTION | PD_NOCURRENTPAGE | PD_USEDEVMODECOPIESANDCOLLATE,
        nMaxPageRanges: ranges.len() as u32,
        lpPageRanges: ranges.as_mut_ptr(),
        nMinPage: 1,
        nMaxPage: pages,
        nCopies: 1,
        nStartPage: START_PAGE_GENERAL,
        ..Default::default()
    };
    PRINT_DIALOG_OPEN.store(false, Ordering::Relaxed);
    let dialog_done = Arc::new(AtomicBool::new(false));
    let watcher = watch_print_dialog(owner, Arc::clone(&dialog_done));
    // SAFETY: `dialog` is a filled PRINTDLGEXW whose page-range buffer outlives the call; the handles it returns
    // are copied and freed below.
    let shown = unsafe { PrintDlgExW(&mut dialog) };
    dialog_done.store(true, Ordering::Relaxed);
    let _ = watcher.join();
    PRINT_DIALOG_OPEN.store(false, Ordering::Relaxed);
    shown.map_err(|error| format!("The print dialog could not open: {error}"))?;
    let devmode = dialog.hDevMode;
    let devnames = dialog.hDevNames;
    let choice = if dialog.dwResultAction == PD_RESULT_PRINT {
        // SAFETY: the handles the dialog returned, locked while read.
        let printer = device_name(devnames);
        let devmode = copy_devmode(devmode);
        let page_ranges = if dialog.Flags.contains(PD_PAGENUMS) {
            let count = (dialog.nPageRanges as usize).min(ranges.len());
            ranges[..count]
                .iter()
                .map(|range| (range.nFromPage, range.nToPage))
                .collect()
        } else {
            Vec::new()
        };
        let (devmode_copies, devmode_collate) = devmode_copy_settings(&devmode);
        Some(DialogChoice {
            printer,
            settings: PrintSettings {
                copies: devmode_copies.unwrap_or(dialog.nCopies.max(1)),
                collate: devmode_collate.unwrap_or(true),
                page_ranges,
                devmode,
                ..Default::default()
            },
        })
    } else {
        None
    };
    // SAFETY: the dialog's handles are the caller's to free, once.
    unsafe {
        if !devmode.is_invalid() {
            let _ = GlobalFree(Some(devmode));
        }
        if !devnames.is_invalid() {
            let _ = GlobalFree(Some(devnames));
        }
    }
    Ok(choice)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Gdi::DMCOLLATE_FALSE;

    fn metrics() -> PrinterMetrics {
        PrinterMetrics {
            dpi_x: 600,
            dpi_y: 600,
            physical_width: 4961,
            physical_height: 7016,
            printable_width: 4961,
            printable_height: 7016,
            offset_x: 0,
            offset_y: 0,
        }
    }

    #[test]
    fn page_ranges_and_copy_order_are_app_controlled_without_a_driver_devmode() {
        assert_eq!(
            emission_order(5, &[], 1, true, false).unwrap(),
            vec![0, 1, 2, 3, 4]
        );
        assert_eq!(
            emission_order(5, &[(2, 3), (5, 5)], 2, true, false).unwrap(),
            vec![1, 2, 4, 1, 2, 4]
        );
        assert_eq!(
            emission_order(5, &[(2, 3)], 2, false, false).unwrap(),
            vec![1, 1, 2, 2]
        );
        assert_eq!(
            emission_order(5, &[(2, 3)], 2, false, true).unwrap(),
            vec![1, 2]
        );
    }

    #[test]
    fn page_ranges_are_clamped_at_the_end_and_invalid_ranges_are_errors() {
        assert_eq!(
            emission_order(5, &[(4, 99)], 1, true, false).unwrap(),
            vec![3, 4]
        );
        assert!(emission_order(5, &[(0, 1)], 1, true, false).is_err());
        assert!(emission_order(5, &[(3, 2)], 1, true, false).is_err());
        assert!(emission_order(5, &[(6, 7)], 1, true, false).is_err());
    }

    fn a4_page() -> PageOps {
        let rect: bir_sheet::Op = serde_json::from_value(serde_json::json!({
            "type": "rect",
            "x": 40.0,
            "y": 40.0,
            "w": 180.0,
            "h": 3.0,
            "fill": "#0000ff",
            "stroke": "none",
            "stroke_width": 0.0,
            "matrix": [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
        }))
        .unwrap();
        PageOps {
            size_pt: [595.28, 841.89],
            ops: vec![rect],
        }
    }

    fn await_operation<T: windows::core::RuntimeType>(
        operation: windows_future::IAsyncOperation<T>,
    ) -> Result<T, String> {
        futures::executor::block_on(async { operation.await })
            .map_err(|error| format!("A Windows asynchronous operation failed: {error}"))
    }

    fn await_action(action: windows_future::IAsyncAction) -> Result<(), String> {
        futures::executor::block_on(async { action.await })
            .map_err(|error| format!("A Windows asynchronous action failed: {error}"))
    }

    /// Rasterizes every page of a PDF through Windows' own PDF renderer. The proof uses the same renderer for the
    /// native and driver-written PDFs, so differences in their page structure and pixels are not hidden by two
    /// different PDF engines.
    fn render_pdf_pages(
        path: &std::path::Path,
        width_px: u32,
        height_px: u32,
    ) -> Result<Vec<image::RgbaImage>, String> {
        use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
        use windows::Storage::StorageFile;
        use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
        use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

        // SAFETY: test-thread initialization of the Windows Runtime. A repeated initialization is a harmless
        // success status; initialization is left balanced by the process because cargo owns the test threads.
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let file = await_operation(
            StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
                .map_err(|error| format!("The PDF could not be opened: {error}"))?,
        )?;
        let document = await_operation(
            PdfDocument::LoadFromFileAsync(&file)
                .map_err(|error| format!("The PDF could not be read: {error}"))?,
        )?;
        let count = document
            .PageCount()
            .map_err(|error| format!("The PDF page count could not be read: {error}"))?;
        let mut pages = Vec::new();
        for index in 0..count {
            let page = document
                .GetPage(index)
                .map_err(|error| format!("PDF page {} could not be read: {error}", index + 1))?;
            let options = PdfPageRenderOptions::new()
                .map_err(|error| format!("The PDF render options could not be made: {error}"))?;
            options
                .SetDestinationWidth(width_px)
                .map_err(|error| format!("The PDF render width was refused: {error}"))?;
            options
                .SetDestinationHeight(height_px)
                .map_err(|error| format!("The PDF render height was refused: {error}"))?;
            let stream = InMemoryRandomAccessStream::new()
                .map_err(|error| format!("A PDF render stream could not be made: {error}"))?;
            await_action(
                page.RenderWithOptionsToStreamAsync(&stream, &options)
                    .map_err(|error| {
                        format!("PDF page {} could not be rendered: {error}", index + 1)
                    })?,
            )?;
            let size = stream
                .Size()
                .map_err(|error| format!("The rendered PDF stream size was refused: {error}"))?;
            if size == 0 || size > u64::from(u32::MAX) {
                return Err(format!("PDF page {} rendered to {size} bytes", index + 1));
            }
            let input = stream
                .GetInputStreamAt(0)
                .map_err(|error| format!("The rendered PDF stream could not be read: {error}"))?;
            let reader = DataReader::CreateDataReader(&input)
                .map_err(|error| format!("A rendered PDF reader could not be made: {error}"))?;
            let loaded = await_operation(
                reader
                    .LoadAsync(size as u32)
                    .map_err(|error| format!("The rendered PDF bytes could not load: {error}"))?,
            )?;
            let mut bytes = vec![0u8; loaded as usize];
            reader
                .ReadBytes(&mut bytes)
                .map_err(|error| format!("The rendered PDF bytes could not be read: {error}"))?;
            let rendered = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                .map_err(|error| format!("The PDF render was not a PNG: {error}"))?
                .to_rgba8();
            if rendered.dimensions() != (width_px, height_px) {
                return Err(format!(
                    "PDF page {} rendered at {:?}, not {width_px}x{height_px}",
                    index + 1,
                    rendered.dimensions()
                ));
            }
            pages.push(rendered);
        }
        Ok(pages)
    }

    fn rgba_stats(left: &image::RgbaImage, right: &image::RgbaImage) -> (f64, f64, u8) {
        assert_eq!(left.dimensions(), right.dimensions());
        let mut absolute = 0u64;
        let mut squared = 0u64;
        let mut maximum = 0u8;
        let mut channels = 0u64;
        for (a, b) in left
            .as_raw()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(right.as_raw().as_chunks::<4>().0.iter())
        {
            for channel in 0..3 {
                let difference = a[channel].abs_diff(b[channel]);
                absolute += u64::from(difference);
                squared += u64::from(difference) * u64::from(difference);
                maximum = maximum.max(difference);
                channels += 1;
            }
        }
        (
            absolute as f64 / channels as f64,
            (squared as f64 / channels as f64).sqrt(),
            maximum,
        )
    }

    fn raster_hash(image: &image::RgbaImage) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        image.as_raw().hash(&mut hash);
        hash.finish()
    }

    /// Copies one opaque strip into another image. The proof images are tens of millions of pixels, so the per-pixel
    /// blending iterator in `imageops::overlay` is needlessly slow in a debug test.
    fn overlay_replace(
        canvas: &mut image::RgbaImage,
        strip: &image::RgbaImage,
        x: i64,
        y: i64,
    ) -> Result<(), String> {
        if x < 0
            || y < 0
            || x as u64 + u64::from(strip.width()) > u64::from(canvas.width())
            || y as u64 + u64::from(strip.height()) > u64::from(canvas.height())
        {
            return Err("A proof raster strip lies outside its page.".to_owned());
        }
        let x = x as usize;
        let y = y as usize;
        let canvas_width = canvas.width() as usize;
        let strip_width = strip.width() as usize;
        let canvas_bytes: &mut [u8] = std::ops::DerefMut::deref_mut(canvas);
        for row in 0..strip.height() as usize {
            let source_start = row * strip_width * 4;
            let target_start = ((y + row) * canvas_width + x) * 4;
            let bytes = strip_width * 4;
            canvas_bytes[target_start..target_start + bytes]
                .copy_from_slice(&strip.as_raw()[source_start..source_start + bytes]);
        }
        Ok(())
    }

    fn xml_attr<'a>(text: &'a str, name: &str) -> Option<&'a str> {
        let key = format!("{name}=\"");
        let start = text.find(&key)? + key.len();
        let end = text[start..].find('"')? + start;
        Some(&text[start..end])
    }

    fn xml_number(text: &str, name: &str) -> Result<f64, String> {
        xml_attr(text, name)
            .and_then(|value| value.parse::<f64>().ok())
            .ok_or_else(|| format!("XPS XML is missing a numeric {name}"))
    }

    /// Rasterizes an XPS package's fixed pages by honouring every image brush's viewport. The XPS driver stores the
    /// print bands as separate PNG resources, so bitmap presence alone proves nothing: placement comes from these
    /// viewport coordinates, at XPS's 96 units per inch converted back to the printer device resolution.
    fn xps_composited_pages(
        path: &std::path::Path,
        dpi: f64,
        width_px: u32,
        height_px: u32,
    ) -> Result<Vec<image::RgbaImage>, String> {
        use std::io::Read;
        let file = std::fs::File::open(path)
            .map_err(|error| format!("The XPS file could not be opened: {error}"))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|error| format!("The XPS file is not a package: {error}"))?;
        let mut page_names = Vec::new();
        for index in 0..archive.len() {
            let name = archive
                .by_index(index)
                .map_err(|error| format!("XPS package part {index} could not be read: {error}"))?
                .name()
                .to_owned();
            if name.to_ascii_lowercase().ends_with(".fpage") {
                page_names.push(name);
            }
        }
        page_names.sort_by_key(|name| {
            std::path::Path::new(name)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| stem.parse::<u32>().ok())
                .unwrap_or(u32::MAX)
        });
        if page_names.is_empty() {
            return Err("The XPS package has no fixed pages.".to_owned());
        }
        let scale = dpi / 96.0;
        let mut pages = Vec::new();
        for page_name in page_names {
            let mut xml = String::new();
            archive
                .by_name(&page_name)
                .map_err(|error| format!("XPS page {page_name} could not be read: {error}"))?
                .read_to_string(&mut xml)
                .map_err(|error| format!("XPS page {page_name} is not UTF-8: {error}"))?;
            let page_width = (xml_number(&xml, "Width")? * scale).round() as u32;
            let page_height = (xml_number(&xml, "Height")? * scale).round() as u32;
            if page_width != width_px || page_height != height_px {
                return Err(format!(
                    "XPS page {page_name} is {page_width}x{page_height}, expected {width_px}x{height_px}"
                ));
            }
            let mut canvas = image::RgbaImage::from_pixel(
                width_px,
                height_px,
                image::Rgba([255, 255, 255, 255]),
            );
            let mut brushes = 0usize;
            for start in xml.match_indices("<ImageBrush").map(|(at, _)| at) {
                let end = xml[start..]
                    .find("/>")
                    .ok_or_else(|| format!("XPS page {page_name} has an unclosed image brush"))?
                    + start;
                let brush = &xml[start..end];
                let source = xml_attr(brush, "ImageSource")
                    .ok_or_else(|| {
                        format!("XPS page {page_name} has an image brush without a source")
                    })?
                    .trim_start_matches('/')
                    .to_owned();
                let viewport = xml_attr(brush, "Viewport").ok_or_else(|| {
                    format!("XPS page {page_name} has an image brush without a viewport")
                })?;
                let numbers = viewport
                    .split(',')
                    .map(|part| part.trim().parse::<f64>())
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|error| format!("XPS viewport {viewport} is not numeric: {error}"))?;
                if numbers.len() != 4 {
                    return Err(format!(
                        "XPS viewport {viewport} does not have four numbers"
                    ));
                }
                let x = (numbers[0] * scale).round() as i64;
                let y = (numbers[1] * scale).round() as i64;
                let width = (numbers[2] * scale).round() as u32;
                let height = (numbers[3] * scale).round() as u32;
                let mut bytes = Vec::new();
                archive
                    .by_name(&source)
                    .map_err(|error| format!("XPS image {source} could not be read: {error}"))?
                    .read_to_end(&mut bytes)
                    .map_err(|error| format!("XPS image {source} could not be read: {error}"))?;
                let decoded = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
                    .map_err(|error| format!("XPS image {source} could not be decoded: {error}"))?
                    .to_rgba8();
                if decoded.dimensions() != (width, height) {
                    return Err(format!(
                        "XPS image {source} is {:?}, but its viewport is {width}x{height}",
                        decoded.dimensions()
                    ));
                }
                overlay_replace(&mut canvas, &decoded, x, y)?;
                brushes += 1;
            }
            if brushes == 0 {
                return Err(format!("XPS page {page_name} has no raster image brushes"));
            }
            pages.push(canvas);
        }
        Ok(pages)
    }

    fn proof_document(form: &str) -> (bir_sheet::PrintState, Vec<PageOps>) {
        let slug = bir_app_api::bir_module::print_slug_for(form)
            .unwrap_or_else(|| panic!("{form}: no print slug"));
        let input =
            bir_sheet::PrintState::new(slug, 1, std::collections::BTreeMap::new(), None, false)
                .unwrap_or_else(|error| panic!("{form}: {error}"));
        let ops = super::super::committed_page_ops(&input)
            .unwrap_or_else(|error| panic!("{form}: {error}"));
        (input, ops)
    }

    /// The exact bytes print_to sends: lane-C bands in the same 64-row chunks, on the driver's white A4 device page.
    fn banded_device_raster(
        page: &PageOps,
        dpi: f64,
        width_px: u32,
        height_px: u32,
    ) -> Result<image::RgbaImage, String> {
        let (_, contract_height) = page_dimensions_xy_px(page, dpi, dpi);
        if contract_height > height_px {
            return Err("A contract raster is larger than the printer page.".to_owned());
        }
        let mut canvas =
            image::RgbaImage::from_pixel(width_px, height_px, image::Rgba([255, 255, 255, 255]));
        let mut rasterizer = PageRasterizer::new(page, dpi)
            .map_err(|error| format!("The proof raster page could not be made: {error}"))?;
        let mut y = 0u32;
        while y < contract_height {
            let rows = 64u32.min(contract_height - y);
            let band = rasterizer
                .rasterize_band(y, y + rows)
                .map_err(|error| format!("A proof raster band could not be made: {error}"))?;
            if band.width_px != width_px || band.height_px != rows {
                return Err("A proof raster band had the wrong dimensions.".to_owned());
            }
            let band_image = image::RgbaImage::from_raw(band.width_px, band.height_px, band.rgba)
                .ok_or_else(|| "A proof raster band was malformed.".to_owned())?;
            overlay_replace(&mut canvas, &band_image, 0, i64::from(y))?;
            y += rows;
        }
        Ok(canvas)
    }

    /// The lane proof: the four named forms go through print_to on both virtual printers. Print-to-PDF output is
    /// checked for page count and A4 size, with its JPEG raster metrics recorded; XPS output is composited from its
    /// band placements and held to the lossless device raster. Ignored normally because it is intentionally slow.
    #[test]
    #[ignore = "needs Microsoft Print to PDF and Microsoft XPS Document Writer"]
    fn proof_forms_print_and_compare_with_native_pdfs() {
        let folder = tempfile::tempdir().unwrap();
        for form in ["0605", "1702RT", "2551Q", "2307"] {
            let (input, ops) = proof_document(form);
            let native_pdf = super::super::native_windows_pdf(&input, form)
                .unwrap_or_else(|error| panic!("{form}: {error}"));
            let native_path = folder.path().join(format!("{form}-native.pdf"));
            std::fs::write(&native_path, &native_pdf).unwrap();
            let probe = super::super::probe_pdf(&native_path).unwrap();
            assert_eq!(probe.pages as usize, ops.len(), "{form}");
            assert!((probe.width_pt - 595.28).abs() < 1.5, "{form}: {probe:?}");
            assert!((probe.height_pt - 841.89).abs() < 1.5, "{form}: {probe:?}");

            let mut reports = Vec::new();
            for (printer, suffix) in [
                ("Microsoft Print to PDF", "printed.pdf"),
                ("Microsoft XPS Document Writer", "printed.xps"),
            ] {
                let output = folder.path().join(format!("{form}-{suffix}"));
                let settings = PrintSettings {
                    job_name: format!("lane-d-proof-{form}"),
                    output: Some(output.clone()),
                    ..Default::default()
                };
                let outcome = print_to(printer, &settings, &ops).unwrap();
                let report = match outcome {
                    PrintOutcome::Printed(report) => report,
                    PrintOutcome::Cancelled => panic!("{form} on {printer}: proof print cancelled"),
                };
                reports.push((printer, output, report));
            }
            for (printer, output, report) in &reports {
                assert_eq!(report.pages as usize, ops.len(), "{form} on {printer}");
                assert_eq!(report.dpi_x, 600, "{form} on {printer}");
                assert_eq!(report.dpi_y, 600, "{form} on {printer}");
                assert!(
                    output.metadata().unwrap().len() > 1000,
                    "{form} on {printer}"
                );
            }

            let proof_width = 2481;
            let proof_height = 3508;
            let native_pages = render_pdf_pages(&native_path, proof_width, proof_height)
                .unwrap_or_else(|error| panic!("{form} native PDF: {error}"));
            let printed_path = &reports[0].1;
            let printed_probe = super::super::probe_pdf(printed_path).unwrap();
            assert_eq!(
                printed_probe.pages as usize,
                ops.len(),
                "{form} printed PDF"
            );
            assert!(
                (printed_probe.width_pt - 595.28).abs() < 1.5,
                "{form}: {printed_probe:?}"
            );
            assert!(
                (printed_probe.height_pt - 841.89).abs() < 1.5,
                "{form}: {printed_probe:?}"
            );
            let printed_pages = render_pdf_pages(printed_path, proof_width, proof_height)
                .unwrap_or_else(|error| panic!("{form} printed PDF: {error}"));
            assert_eq!(printed_pages.len(), native_pages.len(), "{form}");
            for (index, (printed, native)) in printed_pages.iter().zip(&native_pages).enumerate() {
                // This printer JPEG-compresses the bands, so the comparison is recorded evidence rather than a
                // lane-D threshold. Exact raster transport is proved below through the lossless XPS package.
                let (mae, rmse, maximum) = rgba_stats(printed, native);
                eprintln!(
                    "{form} PDF page {}: printed/native mae {mae}, rmse {rmse}, max {maximum}",
                    index + 1
                );
            }

            let xps_images = xps_composited_pages(&reports[1].1, 600.0, 4961, 7016)
                .unwrap_or_else(|error| panic!("{form} XPS: {error}"));
            assert_eq!(xps_images.len(), ops.len(), "{form} XPS page images");
            for (index, (image, page)) in xps_images.iter().zip(&ops).enumerate() {
                let raster = banded_device_raster(page, 600.0, 4961, 7016)
                    .unwrap_or_else(|error| panic!("{form} expected raster: {error}"));
                let (mae, rmse, maximum) = rgba_stats(&raster, image);
                let different = raster
                    .as_raw()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(image.as_raw().as_chunks::<4>().0.iter())
                    .filter(|(a, b)| a[..3] != b[..3])
                    .count();
                eprintln!(
                    "{form} XPS page {}: mae {mae}, rmse {rmse}, max {maximum}, different {different}",
                    index + 1
                );
                assert_eq!(
                    raster_hash(&raster),
                    raster_hash(image),
                    "{form} XPS page {} lossless raster",
                    index + 1
                );
            }
        }
    }

    #[test]
    fn device_pages_are_placed_from_the_printable_origin_without_scaling() {
        let mut hard_margin = metrics();
        hard_margin.printable_width = 4881;
        hard_margin.printable_height = 6956;
        hard_margin.offset_x = 40;
        hard_margin.offset_y = 30;
        let fit = placement_for(hard_margin, &a4_page(), 600.0, 600.0);
        assert_eq!(fit.width, 4961);
        assert_eq!(fit.height, 7016);
        assert_eq!(fit.scale, 1.0);
        assert_eq!((fit.x, fit.y), (-40, -30));
    }

    #[test]
    fn zero_margin_devices_keep_the_full_page_at_scale_one() {
        let fit = placement_for(metrics(), &a4_page(), 600.0, 600.0);
        assert_eq!(fit.scale, 1.0);
        assert_eq!((fit.x, fit.y), (0, 0));
        assert_eq!((fit.width, fit.height), (4961, 7016));
    }

    #[test]
    fn non_square_device_dpi_scales_each_axis_independently() {
        let fit = placement_for(metrics(), &a4_page(), 600.0, 300.0);
        assert_eq!(fit.scale, 1.0);
        assert_eq!((fit.width, fit.height), (4961, 3508));
        assert_eq!(
            page_dimensions_xy_px(&a4_page(), 600.0, 300.0),
            (fit.width as u32, fit.height as u32)
        );
    }

    #[test]
    fn half_inch_hard_margins_shrink_the_raster_and_centre_it_on_the_paper() {
        let mut hard_margin = metrics();
        hard_margin.printable_width = 4361;
        hard_margin.printable_height = 6416;
        hard_margin.offset_x = 300;
        hard_margin.offset_y = 300;
        let fit = placement_for(hard_margin, &a4_page(), 600.0, 600.0);
        assert!((fit.scale - 0.879115710253998).abs() < 0.0000000001);
        assert_eq!((fit.width, fit.height), (4361, 6168));
        assert_eq!((fit.x, fit.y), (0, 124));
        assert_eq!(
            page_dimensions_xy_px(&a4_page(), 600.0 * fit.scale, 600.0 * fit.scale),
            (fit.width as u32, fit.height as u32)
        );
    }

    #[test]
    fn hard_margin_offsets_apply_to_whole_page_device_band_rows() {
        let placement = Placement {
            x: -100,
            y: -120,
            width: 4961,
            height: 7016,
            scale: 1.0,
        };
        assert_eq!(device_band_destination(&placement, 0), (-100, -120));
        assert_eq!(device_band_destination(&placement, 128), (-100, 8));
        assert_eq!(
            device_band_destination(&placement, 7016),
            (-100, placement.y + placement.height)
        );
    }

    /// The direct spooler proof seam. Ignored in normal runs because it needs the two virtual printers and a
    /// running spooler; run it explicitly on a Windows proof machine.
    #[test]
    #[ignore = "needs Microsoft Print to PDF and Microsoft XPS Document Writer"]
    fn virtual_printers_accept_one_banded_a4_page() {
        let folder = tempfile::tempdir().unwrap();
        let page = a4_page();
        for (printer, name) in [
            ("Microsoft Print to PDF", "out.pdf"),
            ("Microsoft XPS Document Writer", "out.xps"),
        ] {
            let output = folder.path().join(name);
            let settings = PrintSettings {
                job_name: "lane-d-proof".to_owned(),
                output: Some(output.clone()),
                ..Default::default()
            };
            let report = match print_to(printer, &settings, std::slice::from_ref(&page)).unwrap() {
                PrintOutcome::Printed(report) => report,
                PrintOutcome::Cancelled => panic!("{printer}: proof print cancelled"),
            };
            assert_eq!(report.pages, 1);
            assert_eq!(report.dpi_x, 600);
            assert_eq!(report.dpi_y, 600);
            assert_eq!(report.offset_x, 0);
            assert_eq!(report.offset_y, 0);
            assert!(report.bands >= 55, "{report:?}");
            assert!(std::fs::metadata(&output).unwrap().len() > 1000);
            if name == "out.pdf" {
                let probe = super::super::probe_pdf(&output).unwrap();
                assert_eq!(probe.pages, 1);
                assert!((probe.width_pt - 595.32).abs() < 0.2, "{probe:?}");
                assert!((probe.height_pt - 841.92).abs() < 0.2, "{probe:?}");
            } else {
                let images = xps_composited_pages(&output, 600.0, 4961, 7016).unwrap();
                assert_eq!(images.len(), 1);
                let expected = banded_device_raster(&page, 600.0, 4961, 7016).unwrap();
                assert_eq!(raster_hash(&expected), raster_hash(&images[0]));
            }
        }
    }

    #[test]
    fn forcing_the_sheet_page_size_sets_the_paper_fields_without_touching_driver_bytes() {
        let mut bytes = vec![0u8; size_of::<DEVMODEW>() + 17];
        let ptr = bytes.as_mut_ptr() as *mut DEVMODEW;
        // SAFETY: the vector is one DEVMODEW plus tail bytes; the write is unaligned-safe and the tail is ours.
        unsafe {
            let mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                dmDriverExtra: 17,
                ..Default::default()
            };
            std::ptr::write_unaligned(ptr, mode);
        }
        bytes[size_of::<DEVMODEW>()] = 99;
        let forced = force_page_size(bytes, [595.28, 841.89]).unwrap();
        // SAFETY: read the header of the byte vector without assuming alignment.
        let mode = unsafe { std::ptr::read_unaligned(forced.as_ptr() as *const DEVMODEW) };
        // SAFETY: the union field of the header bytes read above.
        unsafe {
            assert_eq!(mode.Anonymous1.Anonymous1.dmPaperSize, DMPAPER_A4 as i16);
            assert_eq!(
                mode.Anonymous1.Anonymous1.dmOrientation,
                DMORIENT_PORTRAIT as i16
            );
            assert_eq!(mode.Anonymous1.Anonymous1.dmPaperWidth, 2100);
            assert_eq!(mode.Anonymous1.Anonymous1.dmPaperLength, 2970);
        }
        assert_eq!(forced[size_of::<DEVMODEW>()], 99);
    }

    #[test]
    fn sheet_paper_sizes_pick_standard_codes_or_a_custom_size() {
        assert_eq!(paper_tenths_mm([612.0, 792.0]).unwrap(), (2159, 2794));
        assert_eq!(paper_code(2159, 2794), DMPAPER_LETTER as i16);
        assert_eq!(paper_code(2159, 3556), DMPAPER_LEGAL as i16);
        assert_eq!(paper_code(2100, 2970), DMPAPER_A4 as i16);
        assert_eq!(paper_code(2159, 3302), DMPAPER_FOLIO as i16);
        assert_eq!(paper_code(2000, 2000), DMPAPER_USER as i16);
    }

    #[test]
    fn mixed_sheet_paper_sizes_are_refused() {
        let a4 = a4_page();
        let mut letter = a4_page();
        letter.size_pt = [612.0, 792.0];
        assert_eq!(
            document_paper_size(&[a4.clone(), a4]).unwrap(),
            [595.28, 841.89]
        );
        assert!(document_paper_size(&[a4_page(), letter]).is_err());
    }

    #[test]
    #[ignore = "needs Microsoft XPS Document Writer"]
    fn a_cancelled_spooler_job_is_not_an_error() {
        let folder = tempfile::tempdir().unwrap();
        let output = folder.path().join("cancelled.xps");
        let cancel = PrintCancel::default();
        cancel.cancel();
        let settings = PrintSettings {
            job_name: "lane-d-cancel-proof".to_owned(),
            output: Some(output.clone()),
            cancel,
            ..Default::default()
        };
        let outcome = print_to(
            "Microsoft XPS Document Writer",
            &settings,
            std::slice::from_ref(&a4_page()),
        )
        .unwrap();
        assert_eq!(outcome, PrintOutcome::Cancelled);
        assert!(!output.exists(), "a cancelled job must not spool output");
    }

    #[test]
    fn copies_and_collation_are_read_only_when_devmode_fields_say_so() {
        let mut bytes = vec![0u8; size_of::<DEVMODEW>()];
        let ptr = bytes.as_mut_ptr() as *mut DEVMODEW;
        // SAFETY: the vector is one DEVMODEW long and the write/read are unaligned-safe.
        unsafe {
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                dmCollate: DMCOLLATE_FALSE,
                ..Default::default()
            };
            mode.Anonymous1.Anonymous1.dmCopies = 3;
            std::ptr::write_unaligned(ptr, mode);
        }
        assert_eq!(devmode_copy_settings(&bytes), (None, None));

        // SAFETY: same DEVMODEW byte vector as above.
        unsafe {
            let mut mode = std::ptr::read_unaligned(ptr as *const DEVMODEW);
            mode.dmFields |= DM_COPIES | DM_COLLATE;
            std::ptr::write_unaligned(ptr, mode);
        }
        assert_eq!(devmode_copy_settings(&bytes), (Some(3), Some(false)));
    }
}
