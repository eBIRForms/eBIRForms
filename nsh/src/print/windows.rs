//! Windows printing through the print system's device context (the HTML-removal lane-D spike).
//!
//! The public seam is [`print_to`]: it takes already rasterized pages and a printer name, so tests and the lane-C
//! raster painter call the same path the print dialog fronts. This module owns the DEVMODE paper rule, the spooler
//! job, page placement and banded `StretchDIBits` writes; it does not use WebView2.

// The lane landed as a hand-off spike: the preview command is not wired to these items yet.
#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::GlobalFree;
use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDCW, DEVMODEW, DIB_RGB_COLORS, DM_ORIENTATION,
    DM_OUT_BUFFER, DM_PAPERLENGTH, DM_PAPERSIZE, DM_PAPERWIDTH, DMORIENT_PORTRAIT, DMPAPER_A4,
    DeleteDC, GetDeviceCaps, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX,
    PHYSICALOFFSETY, PHYSICALWIDTH, SRCCOPY, StretchDIBits, VERTRES,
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
use windows::core::{HSTRING, PCWSTR, w};

/// The largest raster resolution the printer path uses. A higher-resolution printer still receives a 600-dpi
/// raster, stretched by the printer driver only when the page placement scales it.
pub const MAX_PRINT_DPI: u32 = 600;

/// One rasterized page, in straight RGBA pixels. Its physical size is `width / dpi` by `height / dpi` inches.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintPage {
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub rgba: Vec<u8>,
}

impl PrintPage {
    /// A blank page of `width` by `height` pixels at `dpi`, for tests of the spooler path.
    pub fn blank(width: u32, height: u32, dpi: u32) -> Self {
        Self {
            width,
            height,
            dpi,
            rgba: vec![255; width as usize * height as usize * 4],
        }
    }

    fn checked(&self) -> Result<(), String> {
        let expected = self.width as usize * self.height as usize * 4;
        if self.width == 0 || self.height == 0 || self.dpi == 0 || self.rgba.len() != expected {
            Err("A print page does not match its size.".to_owned())
        } else {
            Ok(())
        }
    }
}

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
/// the driver for its default DEVMODE, then applies the A4 rule to that copy.
#[derive(Clone, Debug)]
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

/// The page's fit on paper. Printer DC coordinates are measured from the printable origin, so the physical paper
/// edge is normally negative by the hard-margin offset. Margins inside the sheet's 10 pt safety clip only blank
/// paper; margins past it scale the raster until the content box fits the printable area. A scaled page stays
/// centred on the physical sheet.
pub(crate) fn placement_for(metrics: PrinterMetrics, page: &PrintPage) -> Placement {
    let dpi = f64::from(metrics.dpi_x.max(1)).min(f64::from(metrics.dpi_y.max(1)));
    let paper_width = f64::from(page.width) / f64::from(page.dpi) * dpi;
    let paper_height = f64::from(page.height) / f64::from(page.dpi) * dpi;
    let safety = 10.0 / 72.0 * dpi;
    let fit_axis = |paper: f64, physical: i32, printable: i32, offset: i32| {
        let content_half = (paper / 2.0 - safety).max(1.0);
        let physical = f64::from(physical);
        let printable = f64::from(printable);
        let offset = f64::from(offset);
        let left_available = physical / 2.0 - offset;
        let right_available = printable - physical / 2.0 + offset;
        (left_available / content_half)
            .min(right_available / content_half)
            .min(1.0)
            .max(0.01)
    };
    let scale = fit_axis(
        paper_width,
        metrics.physical_width,
        metrics.printable_width,
        metrics.offset_x,
    )
    .min(fit_axis(
        paper_height,
        metrics.physical_height,
        metrics.printable_height,
        metrics.offset_y,
    ));
    let width = (paper_width * scale).round().max(1.0) as i32;
    let height = (paper_height * scale).round().max(1.0) as i32;
    let x = (-f64::from(metrics.offset_x)
        + (f64::from(metrics.physical_width) - paper_width * scale) / 2.0)
        .round() as i32;
    let y = (-f64::from(metrics.offset_y)
        + (f64::from(metrics.physical_height) - paper_height * scale) / 2.0)
        .round() as i32;
    Placement {
        x,
        y,
        width,
        height,
        scale,
    }
}

/// The zero-based page indexes in emission order. When the driver does not carry copies in its DEVMODE, the app
/// repeats them here: collated copies are document-major, uncollated copies page-major.
pub(crate) fn emission_order(
    pages: usize,
    ranges: &[(u32, u32)],
    copies: u32,
    collate: bool,
    driver_carries_copies: bool,
) -> Vec<usize> {
    let mut selected = Vec::new();
    if ranges.is_empty() {
        selected.extend(0..pages);
    } else {
        for &(from, to) in ranges {
            let from = from.max(1) as usize;
            let to = to.min(pages as u32) as usize;
            for page in from..=to {
                if page <= pages && !selected.contains(&(page - 1)) {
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
    order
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

/// Applies the app's paper rule to a DEVMODE copy: A4 portrait. The driver-private bytes after the DEVMODE header
/// are preserved byte for byte.
pub fn force_a4(mut devmode: Vec<u8>) -> Result<Vec<u8>, String> {
    if devmode.len() < size_of::<DEVMODEW>() {
        return Err("The printer settings are incomplete.".to_owned());
    }
    let ptr = devmode.as_mut_ptr() as *mut DEVMODEW;
    // SAFETY: the buffer is at least one DEVMODEW long. It is read and written as unaligned bytes because the
    // allocation is a byte vector; driver-private bytes outside the header are not touched.
    unsafe {
        let mut mode = std::ptr::read_unaligned(ptr);
        mode.Anonymous1.Anonymous1.dmOrientation = DMORIENT_PORTRAIT as i16;
        mode.Anonymous1.Anonymous1.dmPaperSize = DMPAPER_A4 as i16;
        mode.Anonymous1.Anonymous1.dmPaperWidth = 2100;
        mode.Anonymous1.Anonymous1.dmPaperLength = 2970;
        mode.dmFields |= DM_ORIENTATION | DM_PAPERSIZE | DM_PAPERWIDTH | DM_PAPERLENGTH;
        std::ptr::write_unaligned(ptr, mode);
    }
    Ok(devmode)
}

fn settings_devmode(settings: &PrintSettings, printer: &str) -> Result<Vec<u8>, String> {
    let base = if settings.devmode.is_empty() {
        default_devmode(printer)?
    } else {
        settings.devmode.clone()
    };
    force_a4(base)
}

/// Where one source row band lands on the printer. `Placement` is already in printer-device pixels, so the band
/// must use the full raster-to-device ratio (`placement.height / page.height`); the paper-fit scale alone is only
/// correct when source and printer DPI are already equal.
fn band_destination(
    page: &PrintPage,
    placement: &Placement,
    source_y0: u32,
    source_y1: u32,
) -> (i32, i32, i32, i32) {
    let scale = f64::from(placement.height) / f64::from(page.height);
    let y0 = placement.y + (f64::from(source_y0) * scale).round() as i32;
    let y1 = placement.y + (f64::from(source_y1) * scale).round() as i32;
    (placement.x, y0, placement.width, (y1 - y0).max(1))
}

fn write_page(
    dc: HDC,
    page: &PrintPage,
    placement: &Placement,
    cancel: &PrintCancel,
) -> Result<u32, String> {
    const BAND_ROWS: u32 = 64;
    page.checked()?;
    let mut bands = 0;
    let mut band = vec![0u8; page.width as usize * BAND_ROWS as usize * 4];
    let mut y = 0u32;
    while y < page.height {
        if cancel.cancelled() {
            return Err("Printing was cancelled.".to_owned());
        }
        let rows = BAND_ROWS.min(page.height - y);
        for row in 0..rows as usize {
            let source = ((y as usize + row) * page.width as usize) * 4;
            let target = row * page.width as usize * 4;
            for px in 0..page.width as usize {
                let s = source + px * 4;
                let t = target + px * 4;
                band[t] = page.rgba[s + 2];
                band[t + 1] = page.rgba[s + 1];
                band[t + 2] = page.rgba[s];
                band[t + 3] = 255;
            }
        }
        let source_y0 = y;
        let source_y1 = y + rows;
        let (dest_x, dest_y0, dest_width, dest_height) =
            band_destination(page, placement, source_y0, source_y1);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: page.width as i32,
                biHeight: -(rows as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: (rows * page.width * 4) as u32,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: `band` holds rows * width 32-bit pixels and outlives the call; `info` describes it as a
        // top-down DIB. The DC is live inside its page.
        let written = unsafe {
            StretchDIBits(
                dc,
                dest_x,
                dest_y0,
                dest_width,
                dest_height,
                0,
                0,
                page.width as i32,
                rows as i32,
                Some(band.as_ptr() as *const _),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            )
        };
        if written <= 0 {
            return Err("The printer did not accept a page band.".to_owned());
        }
        bands += 1;
        y += rows;
    }
    Ok(bands)
}

/// The smaller device resolution of `printer` after the A4 DEVMODE rule, capped for raster generation.
pub fn raster_dpi_for(printer: &str, devmode: &[u8]) -> Result<u32, String> {
    let base = if devmode.is_empty() {
        default_devmode(printer)?
    } else {
        devmode.to_vec()
    };
    let devmode = force_a4(base)?;
    let dc = create_dc(printer, &devmode)?;
    let metrics = metrics(dc.0);
    Ok(metrics.dpi_x.min(metrics.dpi_y).min(MAX_PRINT_DPI).max(1))
}

/// Prints raster `pages` on `printer`. This synchronous call is meant for a worker thread; the token in
/// `settings.cancel` is checked before every band, and a cancellation aborts the spooler job.
pub fn print_to(
    printer: &str,
    settings: &PrintSettings,
    pages: &[PrintPage],
) -> Result<PrintReport, String> {
    if pages.is_empty() {
        return Err("There are no pages to print.".to_owned());
    }
    let devmode = settings_devmode(settings, printer)?;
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
    // SAFETY: `title` and `output` outlive the call; `info` is a valid DOCINFOW.
    let job = unsafe { StartDocW(dc.0, &mut info) };
    if job <= 0 {
        return Err(format!("The print job could not start on {printer}."));
    }

    let driver_carries_copies = !settings.devmode.is_empty();
    let order = emission_order(
        pages.len(),
        &settings.page_ranges,
        settings.copies,
        settings.collate,
        driver_carries_copies,
    );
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
    let mut result = Ok(());
    for index in order {
        if settings.cancel.cancelled() {
            result = Err("Printing was cancelled.".to_owned());
            break;
        }
        let page = &pages[index];
        let placement = placement_for(metrics, page);
        // SAFETY: the DC is inside a started document.
        if unsafe { StartPage(dc.0) } <= 0 {
            result = Err(format!("A page could not start on {printer}."));
            break;
        }
        match write_page(dc.0, page, &placement, &settings.cancel) {
            Ok(bands) => {
                report.bands += bands;
                report.placements.push(placement);
            }
            Err(error) => {
                // SAFETY: end the page whose start succeeded before aborting or reporting.
                unsafe {
                    let _ = EndPage(dc.0);
                }
                result = Err(error);
                break;
            }
        }
        // SAFETY: the DC is inside the page started above.
        if unsafe { EndPage(dc.0) } <= 0 {
            result = Err(format!("A page could not finish on {printer}."));
            break;
        }
        report.pages += 1;
    }

    if result.is_ok() && settings.cancel.cancelled() {
        result = Err("Printing was cancelled.".to_owned());
    }
    if result.is_err() {
        // SAFETY: aborting the started job after a cancellation or page error.
        unsafe {
            let _ = AbortDoc(dc.0);
        }
    } else {
        // SAFETY: ending the started job once.
        if unsafe { EndDoc(dc.0) } <= 0 {
            result = Err(format!("The print job could not finish on {printer}."));
        }
    }
    result.map(|()| report)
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
    // SAFETY: `dialog` is a filled PRINTDLGEXW whose page-range buffer outlives the call; the handles it returns
    // are copied and freed below.
    unsafe { PrintDlgExW(&mut dialog) }
        .map_err(|error| format!("The print dialog could not open: {error}"))?;
    let devmode = dialog.hDevMode;
    let devnames = dialog.hDevNames;
    let choice = if dialog.dwResultAction == PD_RESULT_PRINT {
        // SAFETY: the handles the dialog returned, locked while read.
        let printer = device_name(devnames);
        let devmode = copy_devmode(devmode);
        let page_ranges = if dialog.Flags.contains(PD_PAGENUMS) {
            ranges[..dialog.nPageRanges as usize]
                .iter()
                .map(|range| (range.nFromPage, range.nToPage))
                .collect()
        } else {
            Vec::new()
        };
        Some(DialogChoice {
            printer,
            settings: PrintSettings {
                copies: dialog.nCopies.max(1),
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
        assert_eq!(emission_order(5, &[], 1, true, false), vec![0, 1, 2, 3, 4]);
        assert_eq!(
            emission_order(5, &[(2, 3), (5, 5)], 2, true, false),
            vec![1, 2, 4, 1, 2, 4]
        );
        assert_eq!(
            emission_order(5, &[(2, 3)], 2, false, false),
            vec![1, 1, 2, 2]
        );
        assert_eq!(emission_order(5, &[(2, 3)], 2, false, true), vec![1, 2]);
    }

    #[test]
    fn a4_on_a4_is_not_scaled_but_letter_height_scales_it_down() {
        let a4 = PrintPage::blank(4961, 7016, 600);
        let fit = placement_for(metrics(), &a4);
        assert_eq!(fit.scale, 1.0);
        assert_eq!(fit.width, 4961);
        let mut letter = metrics();
        letter.physical_height = 6600;
        letter.printable_height = 6600;
        let fit = placement_for(letter, &a4);
        assert!(fit.scale < 0.97 && fit.scale > 0.96, "{fit:?}");
        let safety = 10.0 / 72.0 * 600.0;
        assert!(
            (7016.0 - 2.0 * safety) * fit.scale <= 6600.0 + 2.0,
            "{fit:?}"
        );
    }

    #[test]
    fn hard_margins_inside_the_safety_do_not_scale_but_past_it_do() {
        let a4 = PrintPage::blank(4961, 7016, 600);
        let mut small = metrics();
        small.printable_width = 4880;
        small.offset_x = 40;
        let fit = placement_for(small, &a4);
        assert_eq!(fit.scale, 1.0);
        assert!(
            fit.x < 0,
            "the hard-margin offset must place blank paper outside the printable origin: {fit:?}"
        );

        let mut marginal = metrics();
        marginal.printable_width = 4761;
        marginal.offset_x = 100;
        let fit = placement_for(marginal, &a4);
        assert!(fit.scale < 1.0, "{fit:?}");
        let safety = 10.0 / 72.0 * 600.0;
        let content_width = (4961.0 - 2.0 * safety) * fit.scale;
        assert!(content_width <= 4761.0 + 2.0, "{fit:?}");
    }

    #[test]
    fn band_destinations_use_the_raster_to_printer_dpi_ratio() {
        let page = PrintPage::blank(1240, 1754, 150);
        let placement = Placement {
            x: -37,
            y: -41,
            width: 4961,
            height: 7016,
            scale: 0.88,
        };
        assert_eq!(
            band_destination(&page, &placement, 0, 64),
            (-37, -41, 4961, 256)
        );
        assert_eq!(
            band_destination(&page, &placement, 64, 128),
            (-37, 215, 4961, 256)
        );
        let (_, _, _, last_height) = band_destination(&page, &placement, 1690, 1754);
        assert_eq!(last_height, 256);
        let (_, end_y, _, _) = band_destination(&page, &placement, 1754, 1754);
        assert_eq!(end_y, placement.y + placement.height);
    }

    fn patterned(width: u32, height: u32, dpi: u32) -> PrintPage {
        let mut page = PrintPage::blank(width, height, dpi);
        for y in 0..height {
            for x in 0..width {
                let at = (y as usize * width as usize + x as usize) * 4;
                let black = x == y || x == y + 1 || (100 < x && x < 700 && 100 < y && y < 104);
                if black {
                    page.rgba[at] = 0;
                    page.rgba[at + 1] = 0;
                    page.rgba[at + 2] = 0;
                } else {
                    page.rgba[at] = (x % 256) as u8;
                    page.rgba[at + 1] = ((x + y) % 256) as u8;
                    page.rgba[at + 2] = 255;
                }
                page.rgba[at + 3] = 255;
            }
        }
        page
    }

    /// The direct spooler proof seam. Ignored in normal runs because it needs the two virtual printers and a
    /// running spooler; run it explicitly on a Windows proof machine.
    #[test]
    #[ignore = "needs Microsoft Print to PDF and Microsoft XPS Document Writer"]
    fn virtual_printers_accept_one_banded_a4_page() {
        let folder = tempfile::tempdir().unwrap();
        let page = patterned(2480, 3508, 300);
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
            let report = print_to(printer, &settings, std::slice::from_ref(&page)).unwrap();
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
            }
        }
    }

    #[test]
    fn forcing_a4_sets_the_paper_fields_without_touching_driver_bytes() {
        let mut bytes = vec![0u8; size_of::<DEVMODEW>() + 17];
        let ptr = bytes.as_mut_ptr() as *mut DEVMODEW;
        // SAFETY: the vector is one DEVMODEW plus tail bytes; the write is unaligned-safe and the tail is ours.
        unsafe {
            let mut mode = DEVMODEW::default();
            mode.dmSize = size_of::<DEVMODEW>() as u16;
            mode.dmDriverExtra = 17;
            std::ptr::write_unaligned(ptr, mode);
        }
        bytes[size_of::<DEVMODEW>()] = 99;
        let forced = force_a4(bytes).unwrap();
        // SAFETY: read the header of the byte vector without assuming alignment.
        let mode = unsafe { std::ptr::read_unaligned(forced.as_ptr() as *const DEVMODEW) };
        // SAFETY: the union field of the header bytes read above.
        unsafe {
            assert_eq!(mode.Anonymous1.Anonymous1.dmPaperSize, DMPAPER_A4 as i16);
            assert_eq!(
                mode.Anonymous1.Anonymous1.dmOrientation,
                DMORIENT_PORTRAIT as i16
            );
        }
        assert_eq!(forced[size_of::<DEVMODEW>()], 99);
    }
}
