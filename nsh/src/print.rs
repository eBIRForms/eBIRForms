//! Print preview, the desktop glue (track D3).
//!
//! NSH has no print API, so this file is ours. What the host functions ask (`print_preview_request`,
//! `print_preview_has_live`, `print_preview_live_update`: see `hooks.rs`, which only delegates here) and what the
//! preview window (TSX, `screens/print/`) needs are answered in four parts:
//!
//! 1. **The document.** The app hands this module a structured `PrintState`: the form slug, exact print writer
//!    map, revision, envelope hash, and receipt/test-send facts. No filled HTML, script, sheet file, or raw writer
//!    map crosses the preview transport.
//! 2. **The live update.** Every platform receives only a new revision: the canvas asks for freshly laid-out
//!    `PageOps`, so no values travel in an executable patch.
//! 3. **The PDF.** macOS, iOS, Linux, Android and Windows write it with bir-sheet's native painter (`PrintState ->
//!    filled_for -> layout -> write_pdf`) and validate/stamp it through bir-print's `finalize_native_pdf`. No
//!    WebView, HTML value parsing or browser capture is in shipped builds; the hidden WKWebView capture compiles
//!    only under the `print-oracle` dev feature on macOS.
//! 4. **Print.** macOS hands the native PDF to PDFKit centered on A4. iOS hands the same final native PDF bytes to
//!    the system print sheet. Linux sends the native PDF directly to printers that accept PDF and otherwise paints
//!    bir-sheet's raster pages in GTK draw-page. Android hands the native PDF bytes to `PrintDocumentAdapter`.
//!    Windows prints directly via Win32 GDI (`print/windows.rs`, banded 600-dpi rasters from `bir-sheet`).
//!
//! **What the window shows.** Every desktop and mobile platform draws the committed sheet's `PageOps` on native
//! canvases (`SheetCanvas`); the press-to-field guide uses the same committed sheet cells.
//!
//! **The page rule** comes from the committed sheet's paper. For the 44 forms that is A4,
//! 595.28 x 841.89 pt, zero margins; `PageOps::size_pt` is what the PDF, raster and print setup use.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
#[cfg(all(windows, target_env = "msvc"))]
use std::sync::LazyLock;
#[cfg(any(target_os = "ios", all(windows, target_env = "msvc")))]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

#[cfg(target_os = "linux")]
use base64::Engine;
use bir_app_api::native_print::form_revision_for_slug;
#[cfg(any(test, feature = "print-oracle"))]
use bir_print::html_output::{merge_single_page_pdfs, normalize_wkpdf_page_from_css_pixels};
use bir_print::pdf_output::PdfExpectation;
use bir_sheet::PrintState;
use nsh_core::file_dialog::{FileFilter, SaveDialog};
use nsh_core::prelude::{Callback, JsObject, PropEnum, Stop, blocking, module, try_os};
#[cfg(any(test, feature = "print-oracle"))]
use sha2::Digest;

const PAPER_WIDTH_PT: f32 = bir_sheet::PAPER_WIDTH_PT as f32;
const PAPER_HEIGHT_PT: f32 = bir_sheet::PAPER_HEIGHT_PT as f32;

#[cfg(all(windows, target_env = "msvc"))]
mod windows;

// Compiled everywhere so the host tests cover it; only iOS has a system print sheet to track.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
mod native_sheet;

/// The sentence of a device that cannot open a second window.
pub const UNAVAILABLE: &str = "Print preview is not available on this device.";

#[cfg(all(windows, target_env = "msvc"))]
static WINDOWS_PRINT_ONE: Mutex<()> = Mutex::new(());

#[cfg(all(windows, target_env = "msvc"))]
static WINDOWS_PRINT_CANCEL: LazyLock<Mutex<Option<windows::PrintCancel>>> =
    LazyLock::new(|| Mutex::new(None));

/// The one iOS system print sheet and its waiter.
#[cfg(target_os = "ios")]
static NATIVE_SHEET: Mutex<native_sheet::NativeSheet> =
    Mutex::new(native_sheet::NativeSheet::new());

/// The iOS sheet slot, whatever a panicking holder left in it.
#[cfg(target_os = "ios")]
fn native_sheet() -> std::sync::MutexGuard<'static, native_sheet::NativeSheet> {
    NATIVE_SHEET
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Whether this request's system print sheet (iOS) or system print preview (Android) is up. Other platforms never
/// answer true.
fn native_shown(request_id: &str) -> bool {
    #[cfg(target_os = "ios")]
    return native_sheet().is_shown(Some(request_id));
    #[cfg(target_os = "android")]
    return crate::print_android::shown(request_id);
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    {
        let _ = request_id;
        false
    }
}

/// What happened to a preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum PrintEventKind {
    /// A preview was asked for: open its window, or focus the one that is open (the title may have changed).
    Open,
    /// The open preview has a newer structured input revision.
    Update,
    /// This device cannot open a preview window: say the event's message.
    Unavailable,
}

/// One thing the preview host (TSX) hears from the Rust side.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct PrintEvent {
    /// What happened.
    pub kind: PrintEventKind,
    /// The form code the preview belongs to; one window per key.
    pub key: String,
    /// The session generation and request that own this document, never reused for a replacement.
    pub request_id: String,
    /// The window title the host function chose ("BIR Form 2551Q").
    pub title: String,
    /// The privacy-safe key of the structured print input (`print-state-v1:<hash>`),
    /// never filled HTML, script, or a file URL.
    pub render_key: String,
    /// The structured input revision this event carries.
    pub revision: u64,
    /// How many printed pages the document has.
    pub pages: u32,
    /// The paper it prints on ("A4").
    pub paper: String,
    /// The paper's width in points (595.28 for A4): every sheet of the page is that wide, so the
    /// window works out from it the zoom that Fit width gives a web view's page.
    pub paper_width: f64,
    /// The size the form page itself is laid out in ("Folio"), before it is scaled onto the paper.
    pub sheet: String,
    /// The scale that fits the form page onto the paper (1 when it already fits).
    pub zoom: f64,
    /// A sentence for the person (`unavailable`).
    pub message: Option<String>,
}

// ------------------------------------------------------------------------------------------------ the page rule

/// What the printed document is made of.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PageInfo {
    /// The paper's name ("A4").
    pub paper: String,
    /// The paper's width in points (595.28 for A4).
    pub paper_width: f64,
    /// The name of the form page's own size ("Folio").
    pub sheet: String,
    /// The scale of the form page on the paper.
    pub zoom: f64,
    /// Printed pages (one per `.sheet`).
    pub pages: u32,
}

/// The size an `@page { size: Wpt Hpt }` rule gives, the first one in `css`.
#[cfg(test)]
fn page_size_in(css: &str) -> Option<(f32, f32)> {
    let rest = &css[css.find("@page")?..];
    let rest = &rest[rest.find("size:")? + 5..];
    let end = rest.find([';', '}'])?;
    let mut parts = rest[..end].split_whitespace();
    let w = parts.next()?.trim_end_matches("pt").parse::<f32>().ok()?;
    let h = parts.next()?.trim_end_matches("pt").parse::<f32>().ok()?;
    Some((w, h))
}

/// The name of a paper or sheet size in points (1 pt of slack).
fn size_name(width: f32, height: f32) -> &'static str {
    let is = |w: f32, h: f32| (width - w).abs() < 1.0 && (height - h).abs() < 1.0;
    if is(PAPER_WIDTH_PT, PAPER_HEIGHT_PT) {
        "A4"
    } else if is(612.0, 936.0) {
        "Folio"
    } else if is(612.0, 792.0) {
        "Letter"
    } else if is(612.0, 1008.0) {
        "Legal"
    } else {
        "Custom"
    }
}

/// The paper, the form page's own size and the scale of one on the other, as the document says them: the
/// sheet's own `@page` is the first rule of the page, the paper is the rule `print_sheet::prepare_html` added
/// (`<style id="preview-paper">`), whose `.sheet>.page` rule holds the scale — `transform:scale` on
/// WebKit hosts, `zoom` on Chromium ones. A document with no such style prints on A4 at scale 1.
#[cfg(test)]
pub(crate) fn page_info(html: &str) -> PageInfo {
    let marker = html.find("id=\"preview-paper\"");
    let (head, paper_css) = match marker {
        Some(at) => (&html[..at], &html[at..]),
        None => (html, ""),
    };
    let paper = page_size_in(paper_css).unwrap_or((PAPER_WIDTH_PT, PAPER_HEIGHT_PT));
    let native = page_size_in(head).unwrap_or(paper);
    let zoom = [".sheet>.page{transform:scale(", ".sheet>.page{zoom:"]
        .iter()
        .find_map(|rule| {
            let at = paper_css.find(rule)?;
            let rest = &paper_css[at + rule.len()..];
            rest[..rest.find([';', '}', ')'])?]
                .trim()
                .parse::<f64>()
                .ok()
        })
        .unwrap_or(1.0);
    PageInfo {
        paper: size_name(paper.0, paper.1).to_owned(),
        // As the paper CSS writes it, two decimals: the f32 the rule was read into carries noise.
        paper_width: (f64::from(paper.0) * 100.0).round() / 100.0,
        sheet: size_name(native.0, native.1).to_owned(),
        zoom,
        pages: html.matches("<div class=\"sheet").count() as u32,
    }
}

/// The printed shape of one structured print input, derived from the committed
/// sheet layout rather than HTML markup.
fn page_info_for_state(state: &PrintState) -> Result<PageInfo, String> {
    let filled = bir_sheet::filled_for(state)
        .map_err(|error| format!("The committed sheet did not fill: {error}"))?;
    let pages = bir_sheet::layout(&filled)
        .map_err(|error| format!("The committed sheet did not lay out: {error}"))?;
    let (width, height) = filled
        .papers
        .first()
        .and_then(bir_sheet::FilledPaper::first_page_size)
        .ok_or_else(|| "The committed sheet has no pages.".to_owned())?;
    let zoom = bir_sheet::fit_scale(width, height)
        .map_err(|error| format!("The committed sheet did not fit its paper: {error}"))?;
    let paper_width = pages
        .first()
        .map(|page| page.size_pt[0])
        .unwrap_or(f64::from(PAPER_WIDTH_PT));
    Ok(PageInfo {
        paper: size_name(PAPER_WIDTH_PT, PAPER_HEIGHT_PT).to_owned(),
        paper_width: (paper_width * 100.0).round() / 100.0,
        sheet: size_name(width as f32, height as f32).to_owned(),
        zoom,
        pages: pages.len() as u32,
    })
}

// ------------------------------------------------------------------------------------------------ the document

/// Whether a process with this id is running.
#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    // SAFETY: signal 0 only asks whether the process exists.
    unsafe {
        libc::kill(pid as libc::pid_t, 0) == 0
            || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    }
}

/// Whether a process with this id is running.
#[cfg(all(windows, target_env = "msvc"))]
fn process_alive(pid: u32) -> bool {
    windows_print::process_alive(pid)
}

/// Where a process cannot be asked here every one counts as running, so [`Print::listen`] does not sweep at all
/// there: a stale folder stays until the system cleans its temp folder. (Nothing outside the tests calls it there, so
/// it may stand unused.)
#[cfg(not(any(unix, all(windows, target_env = "msvc"))))]
#[cfg_attr(not(test), allow(dead_code))]
fn process_alive(_pid: u32) -> bool {
    true
}

/// Deletes the `ebirforms-print-<pid>` folders in `parent` of processes that are gone (a quit with a preview open leaves
/// its folder: the window's close event may not run). A folder of a running process, and anything else, stays.
#[cfg_attr(not(any(test, unix)), allow(dead_code))]
fn sweep_stale(parent: &Path, alive: impl Fn(u32) -> bool) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(pid) = name
            .strip_prefix("ebirforms-print-")
            .and_then(|pid| pid.parse::<u32>().ok())
        else {
            continue;
        };
        if pid != std::process::id() && !alive(pid) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// `path` as a file URL (everything but unreserved characters and `/` is percent-encoded).
#[cfg(test)]
fn url_for(path: &Path) -> String {
    file_url(&path.to_string_lossy(), cfg!(windows))
}

/// [`url_for`] for a path's text, on Windows (`windows`) or not. A Windows path's backslashes are its separators and
/// its drive keeps the colon, so `C:\Users\x\sheet.pdf` is `file:///C:/Users/x/sheet.pdf`
/// (encoding both gave `file://C%3A%5CUsers...`, which names no file); a verbatim path (`\\?\C:\...`, what
/// `canonicalize` gives) loses its prefix, and a share (`\\server\share\...`) puts its server in the URL's host.
/// Elsewhere a backslash is a character of a name and is encoded with the rest.
#[cfg(test)]
fn file_url(path: &str, windows: bool) -> String {
    let mut url = String::from("file://");
    let plain: String;
    let mut rest = path;
    if windows {
        plain = match path.strip_prefix(r"\\?\UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => path.strip_prefix(r"\\?\").unwrap_or(path).to_owned(),
        }
        .replace('\\', "/");
        rest = &plain;
        if let Some(share) = rest.strip_prefix("//") {
            rest = share;
        } else if rest.len() >= 2
            && rest.as_bytes()[0].is_ascii_alphabetic()
            && rest.as_bytes()[1] == b':'
        {
            url.push('/');
            url.push_str(&rest[..2]);
            rest = &rest[2..];
        }
    }
    for byte in rest.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                url.push(byte as char)
            }
            other => url.push_str(&format!("%{other:02X}")),
        }
    }
    url
}

/// A folder name for a form code.
fn sanitize(key: &str) -> String {
    let name: String = key
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if name.is_empty() {
        "preview".to_owned()
    } else {
        name
    }
}

/// A random id for one print artifact. The id, never taxpayer text, makes the
/// file name unique without revealing when it was made.
fn random_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// The file/folder stem of one print artifact: form code plus random id.
fn artifact_stem(form: &str) -> String {
    format!("{}-{}", sanitize(form), random_id())
}

/// The live print workspace inside the app's private previews folder. The
/// launch sweep empties the parent; a closing preview removes its own artifact
/// folder.
fn print_work_dir() -> PathBuf {
    bir_core::platform::print_previews_dir().join("print")
}

/// What the OS print queue may call the job: the form number only, never the
/// window title (which may name its own user).
fn print_job_name(form: &str) -> String {
    sanitize(form)
}

fn artifact_dir(root: &Path, stem: &str) -> PathBuf {
    root.join(format!("job-{stem}"))
}

/// A file name for the sheet: `BIR Form 1701Q - Juana Santos` for "BIR Form 1701Q - Juana Santos" with an em dash.
fn file_stem(title: &str) -> String {
    let stem: String = title
        .chars()
        .map(|c| {
            if matches!(
                c,
                '/' | ':' | '\\' | '-' | '\u{2010}'
                    ..='\u{2015}' | '\u{2212}' | '\u{fe58}' | '\u{fe63}' | '\u{ff0d}'
            ) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let stem = stem.trim();
    if stem.is_empty() {
        "Print preview".to_owned()
    } else {
        stem.to_owned()
    }
}

/// Makes `dir` (and any folder above it that is missing) readable by this user only (0700 where modes exist). A folder that
/// is there already must be a real folder of this user (not a link someone left at the predictable name); it is made 0700 too.
fn private_dir(dir: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
        builder.mode(0o700);
        builder.create(dir)?;
        let meta = std::fs::symlink_metadata(dir)?;
        // SAFETY: geteuid only reads the process's own id.
        if !meta.file_type().is_dir() || meta.uid() != unsafe { libc::geteuid() } {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("{} is not a folder of this user", dir.display()),
            ));
        }
        if meta.mode() & 0o777 != 0o700 {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
    #[cfg(not(unix))]
    builder.create(dir)
}

/// Writes `bytes` to a new file at `path` that only this user can read (0600 where modes exist), replacing one there.
fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let _ = std::fs::remove_file(path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(bytes)
}

/// Writes the print PDF of a preview into its marked private folder, named by form
/// plus a random id rather than any window or sheet title.
// Windows and Linux print the sheet natively, so only the tests write a PDF there.
fn handoff_pdf_path(dir: &Path, form: &str) -> PathBuf {
    // Reuse the random private preview folder's own stem for its one PDF. Repeated Print presses
    // then replace that file instead of leaving one random PDF copy each until the window closes.
    let stem = dir
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.strip_prefix("job-").unwrap_or(name).to_owned())
        .unwrap_or_else(|| format!("{}-print", sanitize(form)));
    dir.join(format!("{stem}.pdf"))
}

#[cfg_attr(
    all(any(all(windows, target_env = "msvc"), target_os = "linux"), not(test)),
    allow(dead_code)
)]
fn write_pdf(dir: &Path, form: &str, pdf: &[u8]) -> std::io::Result<PathBuf> {
    private_dir(dir)?;
    bir_core::platform::mark_print_job_folder(dir)?;
    let path = handoff_pdf_path(dir, form);
    write_private(&path, pdf)?;
    Ok(path)
}

/// Deletes a temporary print folder on every exit path. The folder can hold a
/// filled return's PDF, so it must not survive a failed print handoff.
#[cfg(any(target_os = "linux", target_os = "macos"))]
struct PrintJobDir(PathBuf);

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl Drop for PrintJobDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Compares the PDF file at `path` byte-for-byte against the current preview's final native PDF.
fn assert_pdf_bytes_match(
    input: &PrintState,
    form: &str,
    path: &Path,
    read_label: &str,
    mismatch_label: &str,
    hash_label: &str,
) -> Result<(usize, String), String> {
    let (expected, _, _, _) = native_pdf_for(input, form)?;
    let actual =
        std::fs::read(path).map_err(|error| format!("Could not read the {read_label}: {error}"))?;
    let actual_hash = sha256_hex(&actual);
    if actual != expected {
        let expected_hash = sha256_hex(&expected);
        return Err(format!(
            "The {mismatch_label} bytes differ from the final native PDF: {hash_label} sha256 {actual_hash}, expected {expected_hash}"
        ));
    }
    Ok((actual.len(), actual_hash))
}

/// Asserts the private handoff PDF of `key` is exactly the final native output
/// recomputed from its immutable `PrintState`. This is the iOS print/share
/// contract: UIKit receives these bytes, not a WebKit rendering or a raster.
fn assert_native_print_handoff(key: String) -> Result<(usize, String), String> {
    let (input, _title, dir, form, _request) =
        snapshot_with_request(&key).ok_or("The print preview is no longer available.")?;
    // The sheet on screen must be this preview's own, not an older one still up.
    #[cfg(target_os = "ios")]
    if !native_shown(&_request.id) {
        return Err("This preview's native print sheet is not up.".to_owned());
    }
    let path = handoff_pdf_path(&dir, &form);
    assert_pdf_bytes_match(
        &input,
        &form,
        &path,
        "native print handoff PDF",
        "native print handoff",
        "handoff",
    )
}

/// Whether a native system print sheet is tracked as up. The callback shape is
/// platform-neutral; iOS (the print sheet) and Android (the system print preview) answer true.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn native_print_panel_shown() -> bool {
    #[cfg(target_os = "ios")]
    return native_sheet().is_shown(None);
    #[cfg(target_os = "android")]
    return crate::print_android::any_shown();
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    return false;
}

/// Dismisses the native system print sheet when one is tracked. False means
/// this platform has no such sheet to cancel.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn cancel_native_print_panel() -> bool {
    if !native_print_panel_shown() {
        return false;
    }
    #[cfg(target_os = "ios")]
    ios_print::dismiss();
    #[cfg(target_os = "android")]
    return crate::print_android::cancel_shown();
    #[cfg(not(target_os = "android"))]
    return true;
}

/// Registers the native print handoff assertion with the UI-free agent crate (the panel hooks are registered in
/// `lib.rs` through [`cancel_print_panel`] and [`print_panel_shown`], which cover iOS too).
pub(crate) fn install_print_control() {
    bir_app_api::print_control::register_assert_native_print_handoff(assert_native_print_handoff);
}

// ------------------------------------------------------------------------------------------------ the previews

/// One open preview.
struct Preview {
    request: PreviewRequest,
    dir: PathBuf,
    title: String,
    /// The return's form code ("2551Q"), for the canvas gate.
    form: String,
    /// The exact immutable input the window shows now.
    state: PrintState,
    /// Its committed-sheet page shape.
    info: PageInfo,
}

#[derive(Clone, Debug)]
pub(crate) struct PreviewRequest {
    id: String,
    live: Arc<AtomicBool>,
}

impl PreviewRequest {
    pub(crate) fn is_live(&self) -> bool {
        self.live.load(Ordering::SeqCst)
    }

    fn check(&self) -> Result<(), String> {
        if self.is_live() {
            Ok(())
        } else {
            Err("The preview is closed or was replaced.".to_owned())
        }
    }

    fn revoke(&self) {
        self.live.store(false, Ordering::SeqCst);
        #[cfg(target_os = "linux")]
        linux_print::dismiss_for_request(&self.id);
        #[cfg(target_os = "macos")]
        mac::dismiss_for_request(&self.id);
    }
}

fn next_generation() -> u64 {
    static GENERATION: AtomicU64 = AtomicU64::new(1);
    GENERATION.fetch_add(1, Ordering::Relaxed)
}

/// Where events go: the TSX listener in the app, a recorder in tests.
trait Backend {
    fn emit(&self, event: PrintEvent);
}

struct State {
    generation: u64,
    sequence: u64,
    root: PathBuf,
    backend: Option<(u64, Rc<dyn Backend>)>,
    previews: HashMap<String, Preview>,
}

fn event(
    kind: PrintEventKind,
    key: &str,
    title: &str,
    render_key: String,
    revision: u64,
    info: Option<&PageInfo>,
) -> PrintEvent {
    PrintEvent {
        kind,
        key: key.to_owned(),
        request_id: String::new(),
        title: title.to_owned(),
        render_key,
        revision,
        pages: info.map(|info| info.pages).unwrap_or(0),
        paper: info.map(|info| info.paper.clone()).unwrap_or_default(),
        paper_width: info.map(|info| info.paper_width).unwrap_or(0.0),
        sheet: info.map(|info| info.sheet.clone()).unwrap_or_default(),
        zoom: info.map(|info| info.zoom).unwrap_or(1.0),
        message: None,
    }
}

impl State {
    fn new(root: PathBuf) -> Self {
        State {
            generation: next_generation(),
            sequence: 0,
            root,
            backend: None,
            previews: HashMap::new(),
        }
    }

    /// A preview was asked for: the events the host hears. A key already open gets a newer input in place.
    fn request(
        &mut self,
        key: &str,
        title: String,
        input: PrintState,
        form: &str,
    ) -> Result<Vec<PrintEvent>, String> {
        if self.root.as_os_str().is_empty() {
            self.root = print_work_dir();
        }
        if let Some(open) = self.previews.get(key) {
            if input.revision() < open.state.revision() {
                return Ok(Vec::new());
            }
            if input.revision() == open.state.revision()
                && input.envelope_hash() == open.state.envelope_hash()
            {
                return Ok(Vec::new());
            }
        }
        let info = page_info_for_state(&input)?;
        let dir = artifact_dir(&self.root, &artifact_stem(form));
        self.sequence += 1;
        let request = PreviewRequest {
            id: format!("{}-{}", self.generation, self.sequence),
            live: Arc::new(AtomicBool::new(true)),
        };
        let render_key = input.render_key();
        let mut events = Vec::new();
        match self.previews.get_mut(key) {
            None => {
                events.push(event(
                    PrintEventKind::Open,
                    key,
                    &title,
                    render_key,
                    input.revision(),
                    Some(&info),
                ));
                self.previews.insert(
                    key.to_owned(),
                    Preview {
                        request: request.clone(),
                        dir,
                        title,
                        form: form.to_owned(),
                        state: input,
                        info,
                    },
                );
            }
            Some(open) => {
                open.request.revoke();
                open.request = request.clone();
                let revision = input.revision();
                events.push(event(
                    PrintEventKind::Open,
                    key,
                    &title,
                    render_key.clone(),
                    input.revision(),
                    Some(&info),
                ));
                events.push(event(
                    PrintEventKind::Update,
                    key,
                    &title,
                    render_key,
                    revision,
                    Some(&info),
                ));
                open.title = title;
                open.form = form.to_owned();
                open.state = input;
                open.info = info;
            }
        }
        for event in &mut events {
            event.request_id = request.id.clone();
        }
        Ok(events)
    }

    /// The input changed (an edit in the form): the event that brings the window up to it.
    fn update(&mut self, key: &str, input: PrintState) -> Vec<PrintEvent> {
        let Some(open) = self.previews.get_mut(key) else {
            return Vec::new();
        };
        if input.revision() < open.state.revision() {
            return Vec::new();
        }
        if input.envelope_hash() == open.state.envelope_hash() {
            return Vec::new();
        }
        let info = match page_info_for_state(&input) {
            Ok(info) => info,
            Err(error) => {
                tracing::warn!(%error, "print preview: the new committed-sheet input did not lay out");
                return Vec::new();
            }
        };
        let revision = input.revision();
        let mut update = event(
            PrintEventKind::Update,
            key,
            &open.title,
            input.render_key(),
            revision,
            Some(&info),
        );
        update.request_id = open.request.id.clone();
        open.state = input;
        open.info = info;
        vec![update]
    }

    /// The window closed: forget the preview and delete its files.
    fn close(&mut self, key: &str) {
        if let Some(open) = self.previews.remove(key) {
            open.request.revoke();
            let _ = std::fs::remove_dir_all(&open.dir);
        }
        if self.previews.is_empty() {
            let _ = std::fs::remove_dir(&self.root);
        }
    }

    /// Every preview is over (the app quits): forget them all and delete the whole folder.
    fn close_all(&mut self) {
        self.generation = next_generation();
        for open in self.previews.values() {
            open.request.revoke();
        }
        self.previews.clear();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.request.revoke();
    }
}

thread_local! {
    /// The previews of this engine (hooks and TSX calls run on its thread).
    static STATE: RefCell<State> = RefCell::new(State::new(PathBuf::new()));
    /// What ends the last `Print.listen` (to tell it from an older one).
    #[cfg_attr(target_os = "android", allow(clippy::missing_const_for_thread_local, reason = "already const; Clippy misreads Android's thread_local expansion"))]
    static NEXT_BACKEND: Cell<u64> = const { Cell::new(1) };
}

/// The host: events go to the TSX listener (`post` works in a synchronous host call: the listener runs in the next turn).
struct HostBackend {
    listener: Callback<PrintEvent>,
}

impl Backend for HostBackend {
    fn emit(&self, event: PrintEvent) {
        self.listener.post(event);
    }
}

fn backend() -> Option<Rc<dyn Backend>> {
    STATE.with(|state| {
        state
            .borrow()
            .backend
            .as_ref()
            .map(|(_, backend)| Rc::clone(backend))
    })
}

/// Makes `backend` the one that hears events; the id tells it from a later one.
fn install(backend: Rc<dyn Backend>) -> u64 {
    let id = NEXT_BACKEND.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    STATE.with(|state| state.borrow_mut().backend = Some((id, backend)));
    id
}

/// Ends what `install` with this `id` began (a newer host stays).
fn uninstall(id: u64) {
    STATE.with(|state| {
        let mut state = state.borrow_mut();
        if state
            .backend
            .as_ref()
            .is_some_and(|(current, _)| *current == id)
        {
            state.backend = None;
        }
    });
}

// What the hooks call. ---------------------------------------------------------------------------------------------

/// `print_preview_request`: open the preview of one structured print input, or refresh the one open for `key`.
/// No HTML file is read, written, or deleted: the input itself is the transport.
pub(crate) fn request(input: PrintState, title: String, key: String, form: &str) {
    let Some(backend) = backend() else {
        tracing::warn!("the print preview has no window host (screens/print/host is not loaded)");
        return;
    };
    #[cfg(target_os = "android")]
    if Print::native_preview() {
        crate::print_android::invalidate();
    }
    if !device_has_windows() && !previews_natively() && !cfg!(target_os = "android") {
        let mut said = event(
            PrintEventKind::Unavailable,
            &key,
            &title,
            String::new(),
            0,
            None,
        );
        said.message = Some(UNAVAILABLE.to_owned());
        backend.emit(said);
        return;
    }
    match STATE.with(|state| state.borrow_mut().request(&key, title.clone(), input, form)) {
        Ok(events) => events.into_iter().for_each(|event| backend.emit(event)),
        Err(error) => {
            let mut said = event(
                PrintEventKind::Unavailable,
                &key,
                &title,
                String::new(),
                0,
                None,
            );
            said.message = Some(error);
            backend.emit(said);
        }
    }
}

/// Whether this device can open a second window for the sheet: the desktops. A phone build says no at compile time;
/// when the engine's own answer is at hand (a task, not a synchronous call: those have no engine context) it decides
/// too. The TSX host asks `isAvailable` of `nsh/desktop` as well, which is the engine's answer in every call.
fn device_has_windows() -> bool {
    !cfg!(any(target_os = "ios", target_os = "android"))
        && try_os().is_none_or(|os| os.is_desktop())
}

/// Whether this device shows the preview in the system's own print sheet instead of a window of the app (iOS:
/// UIPrintInteractionController). The host then prints the preview at once ([`Print::print`]) instead of opening a window.
fn previews_natively() -> bool {
    cfg!(target_os = "ios")
}

/// `print_preview_has_live`: a window is open for `key` and follows edits.
pub(crate) fn has_live(key: &str) -> bool {
    if cfg!(target_os = "android") {
        return false;
    }
    STATE.with(|state| {
        let state = state.borrow();
        state.backend.is_some() && state.previews.contains_key(key)
    })
}

/// `print_preview_live_update`: store the newer structured input, then notify the preview window to
/// redraw its committed `PageOps` canvas. A host function is a synchronous call of the engine, with
/// no task to hand work to, so the state update runs here.
pub(crate) fn live_update(key: &str, input: PrintState, started: Instant) {
    let Some(backend) = backend() else {
        return;
    };
    if !STATE.with(|state| state.borrow().previews.contains_key(key)) {
        return;
    }
    let events = STATE.with(|state| state.borrow_mut().update(key, input));
    tracing::debug!(
        key,
        elapsed_ms = started.elapsed().as_millis() as u64,
        sent = events.len(),
        "print preview followed an edit"
    );
    events.into_iter().for_each(|event| backend.emit(event));
}

/// The structured input, title, print folder, form and liveness token of `key`'s preview.
fn snapshot_with_request(
    key: &str,
) -> Option<(PrintState, String, PathBuf, String, PreviewRequest)> {
    STATE.with(|state| {
        let state = state.borrow();
        let open = state.previews.get(key)?;
        Some((
            open.state.clone(),
            open.title.clone(),
            open.dir.clone(),
            open.form.clone(),
            open.request.clone(),
        ))
    })
}

/// The structured input, title and print folder of `key`'s preview.
fn snapshot(key: &str) -> Option<(PrintState, String, PathBuf, String)> {
    snapshot_with_request(key).map(|(input, title, dir, form, _)| (input, title, dir, form))
}

// ------------------------------------------------------------------------------------------------ the PDF

// The items below are what the macOS WKWebView print oracle (`mac::make_pdf`) and unit tests use.

/// CSS pixels per PDF point: WebKit captures one point per CSS pixel, the sheets are laid out at 96 per inch.
#[cfg(any(test, feature = "print-oracle"))]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
const CSS_PER_PT: f64 = 96.0 / 72.0;

/// The capture rectangle of one sheet in CSS pixels: exact A4. `NSRect` and PDF geometry are fractional,
/// so rounding this down would clip the sheet's right and bottom edges and drift a little more on every page.
#[cfg(any(test, feature = "print-oracle"))]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn capture_size() -> (f64, f64) {
    (
        f64::from(PAPER_WIDTH_PT) * CSS_PER_PT,
        f64::from(PAPER_HEIGHT_PT) * CSS_PER_PT,
    )
}

/// The rectangle handed to `createPDF`: whole CSS pixels at least as large as exact A4. WebKit rounds
/// fractional output geometry down, so requesting the exact size clips the sheet; the normalizer crops
/// this slight overshoot back to exact A4.
#[cfg(any(test, feature = "print-oracle"))]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn capture_rect_size() -> (f64, f64) {
    let (width, height) = capture_size();
    (width.ceil(), height.ceil())
}

/// Pins every sheet to A4 with no screen gaps, so that sheet i starts at i times the paper height and each
/// capture is exactly one page.
#[cfg(any(test, feature = "print-oracle"))]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
const CAPTURE_CSS: &str = "<style id=\"pdf-capture\">html,body{width:595.28pt !important;margin:0 !important;padding:0 !important;background:#fff !important}\
.sheet{margin:0 !important;box-shadow:none !important;height:841.89pt !important}.sheet::after{content:none !important}</style>";

/// The document with the capture style last in its head.
#[cfg(any(test, feature = "print-oracle"))]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn for_capture(html: &str) -> String {
    match html.rfind("</head>") {
        Some(at) => format!("{}{CAPTURE_CSS}{}", &html[..at], &html[at..]),
        None => format!("{CAPTURE_CSS}{html}"),
    }
}

/// The form revision the frozen print document declares, plus the hash of the exact print
/// document envelope (markup and values) whose render the PDF evidence binds.
#[cfg(any(test, feature = "print-oracle"))]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn print_document_metadata(html: &str) -> Result<(String, String), String> {
    let revision = crate::sheetdoc::document_attr(html, "data-revision")
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "The printed document does not declare its form revision.".to_owned())?;
    let digest = sha2::Sha256::digest(html.as_bytes());
    let envelope_hash = digest
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok((revision, envelope_hash))
}

/// The PDF structure expectation for one printed document, with its real evidence identity.
#[cfg(any(test, feature = "print-oracle"))]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn print_pdf_expectation(
    html: &str,
    form_code: &str,
    page_count: usize,
    width_points: f64,
    height_points: f64,
) -> Result<PdfExpectation, String> {
    let (revision, envelope_hash) = print_document_metadata(html)?;
    Ok(PdfExpectation {
        form_code: form_code.to_owned(),
        revision,
        envelope_hash,
        expected_page_count: page_count,
        width_points,
        height_points,
    })
}

/// Turns one single-page capture per sheet (WebKit's CSS-pixel pages) into one A4 PDF with a page each.
#[cfg(any(test, feature = "print-oracle"))]
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
pub(crate) fn assemble_pdf(pages: &[Vec<u8>], html: &str) -> Result<Vec<u8>, String> {
    let (width, height) = capture_size();
    let expectation = print_pdf_expectation(
        html,
        "preview",
        pages.len(),
        width / CSS_PER_PT,
        height / CSS_PER_PT,
    )?;
    let normalized = pages
        .iter()
        .map(|page| normalize_wkpdf_page_from_css_pixels(page, &expectation))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("A page did not come out as A4: {error}"))?;
    merge_single_page_pdfs(&normalized).map_err(|error| error.to_string())
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One sheet as a PNG data URL: the input GTK's draw-page fallback paints on Linux.
#[cfg(target_os = "linux")]
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetImage {
    /// The picture: a PNG in a `data:` URI.
    pub src: String,
    /// Its width at 100%, in points of the window (CSS pixels of the sheet).
    pub width: f64,
    /// Its height at 100%.
    pub height: f64,
}

/// One fillable cell's hit box and the writer key whose value fills it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetCell {
    /// The cell id (`p1c7`); a Rule 6 continuation band carries its origin
    /// cell's id, so both light up together.
    pub id: String,
    /// The writer key whose value fills the cell (`frm2551Qv2018:txtTIN1`),
    /// empty when the cell is not a known writer box.
    pub writer_key: String,
    /// Hit box top-left in form-page points.
    pub x: f64,
    pub y: f64,
    /// Hit box size in form-page points.
    pub w: f64,
    pub h: f64,
}

/// The committed sheet as the preview canvas takes it: pages of bir-sheet `PageOps`, plus the
/// hit boxes the form guide needs (the ops themselves carry no cells). Coordinates are paper
/// points; every operation's matrix is already the final one `layout` produced.
#[derive(Clone, PartialEq, JsObject)]
pub struct SheetOpsDocument {
    /// One printed A4 page, in print order.
    pub pages: Vec<SheetOpsPage>,
    /// The return's form code ("2551Q").
    pub form: String,
}

/// One printed page of a [`SheetOpsDocument`].
#[derive(Clone, PartialEq, JsObject)]
pub struct SheetOpsPage {
    /// The paper's label ("Page 1 of 2").
    pub label: String,
    /// Paper width in points.
    pub width: f64,
    /// Paper height in points.
    pub height: f64,
    /// The drawing operations in their paint order.
    pub ops: Vec<SheetOp>,
    /// Fillable cells in paper points, for hover and press-to-field.
    pub cells: Vec<SheetCell>,
}

/// One drawing operation. `kind` is `rect`, `path`, `image`, `text`, `clip` or `pop_clip`; fields
/// of the other kinds are empty or zero. Keeping one flat object preserves the operation order
/// without a JS enum. A `clip` (its `x`, `y`, `w`, `h` rectangle under `matrix`) clips every
/// operation up to its paired `pop_clip`, exactly as the PDF painter's group clip does.
#[derive(Clone, PartialEq, JsObject)]
pub struct SheetOp {
    /// `rect`, `path`, `image`, `text`, `clip` or `pop_clip`.
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub fill: String,
    pub stroke: String,
    pub stroke_width: f64,
    pub fill_rule: String,
    pub href: String,
    /// The SVG path data of a path operation.
    pub path: String,
    /// The final affine `[a,b,c,d,e,f]` into paper coordinates.
    pub matrix: Vec<f64>,
    /// Text face ("Arimo", "Tinos").
    pub face: String,
    /// Text size in points.
    pub size: f64,
    pub weight: u16,
    pub italic: bool,
    /// The text box's untransformed left edge (`TextOp::box_x`), independent of horizontal alignment.
    pub box_x: f64,
    /// The text box's untransformed top (`TextOp::box_y`), independent of the vertical anchor.
    pub box_y: f64,
    /// The vertical anchor position (`TextOp::anchor_y`).
    pub anchor_y: f64,
    /// 0 alphabetic baseline, 1 content-box middle.
    pub anchor: u32,
    /// 0 left, 1 centre, 2 right, 3 justified; `x` is already that anchor.
    pub align: u32,
    pub letter_spacing: f64,
    pub word_spacing: f64,
    /// CSS line height in points, for multi-line field values.
    pub line_height: f64,
    /// Whether the field wraps at its content width.
    pub wrap: bool,
    /// Whether glyphs are clipped to the positive `w`/`h` layout box.
    pub clip: bool,
    /// CSS colour (`#000000`).
    pub colour: String,
    pub text: String,
}

impl fmt::Debug for SheetOpsDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SheetOpsDocument")
            .field("pages_len", &self.pages.len())
            .field("form", &self.form)
            .finish()
    }
}

impl fmt::Debug for SheetOpsPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SheetOpsPage")
            .field("label", &self.label)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("ops_len", &self.ops.len())
            .field("cells_len", &self.cells.len())
            .finish()
    }
}

impl fmt::Debug for SheetOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SheetOp")
            .field("kind", &self.kind)
            .field("x", &self.x)
            .field("y", &self.y)
            .field("w", &self.w)
            .field("h", &self.h)
            .field("text", &"<redacted>")
            .finish()
    }
}

impl Default for SheetOp {
    fn default() -> Self {
        Self {
            kind: String::new(),
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            fill: String::new(),
            stroke: String::new(),
            stroke_width: 0.0,
            fill_rule: String::new(),
            href: String::new(),
            path: String::new(),
            matrix: bir_sheet::IDENTITY_MATRIX.to_vec(),
            face: String::new(),
            size: 0.0,
            weight: 400,
            italic: false,
            box_x: 0.0,
            box_y: 0.0,
            anchor_y: 0.0,
            anchor: 0,
            align: 0,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            line_height: 0.0,
            wrap: false,
            clip: false,
            colour: String::new(),
            text: String::new(),
        }
    }
}

fn align_number(align: bir_sheet::TextAlign) -> Result<u32, String> {
    match align {
        bir_sheet::TextAlign::Left => Ok(0),
        bir_sheet::TextAlign::Center => Ok(1),
        bir_sheet::TextAlign::Right => Ok(2),
        bir_sheet::TextAlign::Justify => Ok(3),
        _ => {
            Err("The committed sheet used a text alignment this preview does not know.".to_owned())
        }
    }
}

fn anchor_number(anchor: bir_sheet::TextAnchor) -> Result<u32, String> {
    match anchor {
        bir_sheet::TextAnchor::Baseline => Ok(0),
        bir_sheet::TextAnchor::Middle => Ok(1),
        _ => Err("The committed sheet used a text anchor this preview does not know.".to_owned()),
    }
}

fn flat_op(op: &bir_sheet::Op) -> Result<SheetOp, String> {
    let mut flat = SheetOp::default();
    match op {
        bir_sheet::Op::Rect(op) => {
            flat.kind = "rect".to_owned();
            flat.x = op.x;
            flat.y = op.y;
            flat.w = op.w;
            flat.h = op.h;
            flat.fill = op.fill.clone();
            flat.stroke = op.stroke.clone();
            flat.stroke_width = op.stroke_width;
            flat.matrix = op.matrix.to_vec();
        }
        bir_sheet::Op::Path(op) => {
            flat.kind = "path".to_owned();
            flat.path = op.d.clone();
            flat.fill = op.fill.clone();
            flat.stroke = op.stroke.clone();
            flat.stroke_width = op.stroke_width;
            flat.fill_rule = op.fill_rule.clone();
            flat.matrix = op.matrix.to_vec();
        }
        bir_sheet::Op::Image(op) => {
            flat.kind = "image".to_owned();
            flat.href = op.href.clone();
            flat.x = op.x;
            flat.y = op.y;
            flat.w = op.w;
            flat.h = op.h;
            flat.matrix = op.matrix.to_vec();
        }
        bir_sheet::Op::Text(op) => {
            flat.kind = "text".to_owned();
            flat.x = op.x;
            flat.w = op.w;
            flat.h = op.h;
            flat.face = op.face.clone();
            flat.size = op.size;
            flat.weight = op.weight;
            flat.italic = op.italic;
            flat.box_x = op.box_x;
            flat.box_y = op.box_y;
            flat.anchor_y = op.anchor_y;
            flat.anchor = anchor_number(op.anchor)?;
            flat.align = align_number(op.align)?;
            flat.letter_spacing = op.spacing.letter;
            flat.word_spacing = op.spacing.word;
            flat.line_height = op.line_height;
            flat.wrap = op.wrap;
            flat.clip = op.clip;
            flat.colour = op.colour.clone();
            flat.text = op.text.clone();
            flat.matrix = op.matrix.to_vec();
        }
        bir_sheet::Op::Clip(op) => {
            flat.kind = "clip".to_owned();
            flat.x = op.x;
            flat.y = op.y;
            flat.w = op.w;
            flat.h = op.h;
            flat.matrix = op.matrix.to_vec();
        }
        bir_sheet::Op::PopClip => {
            flat.kind = "pop_clip".to_owned();
        }
        _ => {
            return Err(
                "The committed sheet used a drawing operation this preview does not know."
                    .to_owned(),
            );
        }
    }
    Ok(flat)
}

fn affine_box(matrix: [f64; 6], x: f64, y: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
    let point = |px, py| {
        (
            matrix[0] * px + matrix[2] * py + matrix[4],
            matrix[1] * px + matrix[3] * py + matrix[5],
        )
    };
    let corners = [
        point(x, y),
        point(x + w, y),
        point(x, y + h),
        point(x + w, y + h),
    ];
    let min_x = corners.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
    let min_y = corners.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let max_x = corners
        .iter()
        .map(|p| p.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let max_y = corners
        .iter()
        .map(|p| p.1)
        .fold(f64::NEG_INFINITY, f64::max);
    (min_x, min_y, max_x - min_x, max_y - min_y)
}

fn hit_cells(cells: &[bir_sheet::FilledCell], transform: [f64; 6]) -> Vec<SheetCell> {
    cells
        .iter()
        .filter(|cell| cell.cell.fillable() && !cell.cell.writer_key.is_empty())
        .map(|cell| {
            let hit = cell.cell.hit_box();
            let (x, y, w, h) = affine_box(transform, hit.x, hit.y, hit.w, hit.h);
            SheetCell {
                id: cell.cell.id.clone(),
                writer_key: cell.cell.writer_key.clone(),
                x,
                y,
                w,
                h,
            }
        })
        .collect()
}

/// The committed sheet of one structured print input. `bir_sheet::filled_for` owns the form
/// data, fill, separator stripping, receipt strip and test-send strip.
fn filled_sheet_for(input: &PrintState) -> Result<bir_sheet::FilledSheet, String> {
    bir_sheet::filled_for(input)
        .map_err(|error| format!("The committed sheet did not fill: {error}"))
}

struct PageMeta {
    label: String,
    cells: Vec<SheetCell>,
}

/// The metadata `PageOps` does not carry: paper labels and form-guide hit boxes.
fn page_metas(filled: &bir_sheet::FilledSheet) -> Result<Vec<PageMeta>, String> {
    let mut metas = Vec::new();
    for paper in &filled.papers {
        let base = metas.len();
        for page in &paper.pages {
            metas.push(PageMeta {
                label: paper.label.clone(),
                cells: hit_cells(&page.cells, page.transform),
            });
        }
        for strip in &paper.strips {
            let cells = hit_cells(&strip.cells, strip.transform);
            match strip.placement {
                bir_sheet::FlowPlacement::Page => metas.push(PageMeta {
                    label: paper.label.clone(),
                    cells,
                }),
                bir_sheet::FlowPlacement::Overlay { page_index } => {
                    let Some(meta) = metas.get_mut(base + page_index) else {
                        return Err(
                            "A flow strip overlays a page the committed sheet does not have."
                                .to_owned(),
                        );
                    };
                    meta.cells.extend(cells);
                }
                _ => {
                    return Err(
                        "The committed sheet used a flow placement this preview does not know."
                            .to_owned(),
                    );
                }
            }
        }
    }
    Ok(metas)
}

/// The preview document from committed sheet data: `SheetData -> FilledSheet -> layout() ->
/// PageOps`, flattened only at the JS boundary.
fn sheet_ops_document_for(input: &PrintState, form: &str) -> Result<SheetOpsDocument, String> {
    let filled = filled_sheet_for(input)?;
    let pages = bir_sheet::layout(&filled)
        .map_err(|error| format!("The committed sheet did not lay out: {error}"))?;
    sheet_ops_document_from(&filled, &pages, form)
}

/// The canvas document of one filled sheet and its laid-out pages.
fn sheet_ops_document_from(
    filled: &bir_sheet::FilledSheet,
    pages: &[bir_sheet::PageOps],
    form: &str,
) -> Result<SheetOpsDocument, String> {
    let metas = page_metas(filled)?;
    if pages.len() != metas.len() {
        return Err(format!(
            "The committed sheet laid out {} pages for {} page descriptions.",
            pages.len(),
            metas.len()
        ));
    }
    let mut out = Vec::new();
    for (page, meta) in pages.iter().zip(metas) {
        out.push(SheetOpsPage {
            label: meta.label,
            width: page.size_pt[0],
            height: page.size_pt[1],
            ops: page_ops(&page.ops)?,
            cells: meta.cells,
        });
    }
    Ok(SheetOpsDocument {
        pages: out,
        form: form.to_owned(),
    })
}

/// One page's operations for the canvas, in paint order. Every `clip` is closed by its own
/// `pop_clip` on the same page; a pop without a clip, or a clip left open, is an error.
fn page_ops(ops: &[bir_sheet::Op]) -> Result<Vec<SheetOp>, String> {
    let mut depth = 0usize;
    let mut out = Vec::with_capacity(ops.len());
    for op in ops {
        let flat = flat_op(op)?;
        match flat.kind.as_str() {
            "clip" => depth += 1,
            "pop_clip" => {
                depth = depth.checked_sub(1).ok_or_else(|| {
                    "The committed sheet closed a clip it never opened.".to_owned()
                })?;
            }
            _ => {}
        }
        out.push(flat);
    }
    if depth != 0 {
        return Err("The committed sheet left a clip open at the end of a page.".to_owned());
    }
    Ok(out)
}

/// The laid-out pages of the same committed-sheet fill the canvas draws.
fn native_pages_for(input: &PrintState) -> Result<Vec<bir_sheet::PageOps>, String> {
    let filled = filled_sheet_for(input)?;
    bir_sheet::layout(&filled)
        .map_err(|error| format!("The committed sheet did not lay out: {error}"))
}

#[cfg(all(test, windows, target_env = "msvc"))]
fn native_windows_pdf(input: &PrintState, form: &str) -> Result<Vec<u8>, String> {
    let (bytes, _, _, pages) = native_pdf_for(input, form)?;
    check_a4(&bytes, pages as u32)?;
    Ok(bytes)
}

/// The PDF expectation of already laid-out committed-sheet pages, with their input envelope as
/// its evidence identity.
fn native_pdf_expectation(
    input: &PrintState,
    form: &str,
    pages: &[bir_sheet::PageOps],
) -> Result<PdfExpectation, String> {
    let first = pages
        .first()
        .ok_or_else(|| "The committed sheet produced no pages.".to_owned())?;
    let width = first.size_pt[0];
    let height = first.size_pt[1];
    if pages.iter().any(|page| {
        (page.size_pt[0] - width).abs() > 0.01 || (page.size_pt[1] - height).abs() > 0.01
    }) {
        return Err("The committed sheet produced pages of more than one paper size.".to_owned());
    }
    Ok(PdfExpectation {
        form_code: form.to_owned(),
        revision: form_revision_for_slug(input.slug())?.to_owned(),
        envelope_hash: input.envelope_hash().to_owned(),
        expected_page_count: pages.len(),
        width_points: width,
        height_points: height,
    })
}

/// The native PDF bytes of already laid-out committed-sheet pages.
fn native_pdf_pages_for(
    input: &PrintState,
    form: &str,
    pages: &[bir_sheet::PageOps],
) -> Result<(Vec<u8>, f64, f64, usize), String> {
    let expectation = native_pdf_expectation(input, form, pages)?;
    let mut fonts = bir_sheet::pdf::Fonts::default();
    let bytes = bir_sheet::pdf::write_pdf(pages, &mut fonts)
        .map_err(|error| format!("The native PDF could not be written: {error}"))?;
    let (stamped, _) = bir_print::pdf_output::finalize_native_pdf(&bytes, &expectation)
        .map_err(|error| format!("The native PDF did not validate: {error}"))?;
    Ok((
        stamped,
        expectation.width_points,
        expectation.height_points,
        pages.len(),
    ))
}

/// The native PDF bytes of the same committed-sheet fill the canvas draws.
fn native_pdf_for(input: &PrintState, form: &str) -> Result<(Vec<u8>, f64, f64, usize), String> {
    let pages = native_pages_for(input)?;
    native_pdf_pages_for(input, form, &pages)
}

/// Encode one native RGBA raster page as the PNG data URL GTK's draw-page proof seam consumes.
/// vello_cpu returns premultiplied alpha; PNG carries straight alpha, so colour channels are
/// unpremultiplied here before encoding.
#[cfg(all(target_os = "linux", any(test, debug_assertions)))]
fn raster_png_image(image: bir_sheet::raster::RasterImage) -> Result<SheetImage, String> {
    let mut rgba = image.rgba;
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 {
            pixel[0] = 0;
            pixel[1] = 0;
            pixel[2] = 0;
        } else if alpha != 255 {
            for channel in 0..3 {
                pixel[channel] =
                    ((u32::from(pixel[channel]) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    let mut png = Vec::with_capacity(rgba.len() / 8);
    {
        let mut encoder = png::Encoder::new(&mut png, image.width_px, image.height_px);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        let mut writer = encoder
            .write_header()
            .map_err(|error| format!("The native raster page could not be encoded: {error}"))?;
        writer
            .write_image_data(&rgba)
            .map_err(|error| format!("The native raster page could not be encoded: {error}"))?;
    }
    let mut src = String::with_capacity(png.len() * 4 / 3 + 32);
    src.push_str("data:image/png;base64,");
    base64::engine::general_purpose::STANDARD.encode_string(&png, &mut src);
    Ok(SheetImage {
        src,
        width: f64::from(image.width_px) * 96.0 / image.dpi_x,
        height: f64::from(image.height_px) * 96.0 / image.dpi_y,
    })
}

/// Direct premultiplied ARGB32 raster pages for Linux printers that cannot accept PDF directly.
/// Runs off GTK's main thread and aborts early if the preview is revoked.
#[cfg(target_os = "linux")]
fn native_raster_argb32_for(
    pages: &[bir_sheet::PageOps],
    request: &PreviewRequest,
) -> Result<Option<Vec<linux_print_policy::LinuxRasterPage>>, String> {
    const RASTER_PRINT_DPI: f64 = 192.0;
    let mut out = Vec::with_capacity(pages.len());
    for page in pages {
        if !request.is_live() {
            return Ok(None);
        }
        let image = bir_sheet::raster::rasterize_page(page, RASTER_PRINT_DPI)
            .map_err(|error| format!("The native raster page could not be painted: {error}"))?;
        out.push(
            linux_print_policy::LinuxRasterPage::from_premultiplied_rgba(
                image.rgba,
                image.width_px,
                image.height_px,
            )?,
        );
    }
    if !request.is_live() {
        return Ok(None);
    }
    Ok(Some(out))
}

// Assembled at build time by `nsh/build.rs` from `nsh/canvas-forms/` in sorted order for the
// committed-canvas coverage tests.
#[cfg(test)]
include!(concat!(env!("OUT_DIR"), "/canvas_forms.rs"));

/// What a PDF holds (a probe for tests, and for the toolbar's "Saved" note).
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct PdfProbe {
    /// Its pages.
    pub pages: u32,
    /// The file's size in bytes.
    pub bytes: u32,
    /// The bytes of drawing instructions in all its pages (0: every page is blank).
    pub content_bytes: u32,
    /// The first page's width in points.
    pub width_pt: f64,
    /// The first page's height in points.
    pub height_pt: f64,
    /// The text of the pages as the system reads it (macOS: PDFKit; elsewhere the fonts' ToUnicode maps), the first
    /// [`PROBE_TEXT_CHARS`] characters.
    pub text: String,
}

/// How much of a PDF's text a probe keeps (the 2551Q's labels alone pass 3000 characters).
#[cfg(any(test, debug_assertions, feature = "print-oracle"))]
const PROBE_TEXT_CHARS: usize = 20_000;

#[cfg(any(test, debug_assertions, feature = "print-oracle"))]
fn probe_pdf(path: &Path) -> Result<PdfProbe, String> {
    let bytes = std::fs::metadata(path)
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))?
        .len();
    let document = lopdf::Document::load(path).map_err(|error| format!("Not a PDF: {error}"))?;
    let pages = document.get_pages();
    let mut content_bytes = 0usize;
    for id in pages.values() {
        content_bytes += document
            .get_page_content(*id)
            .map(|content| content.len())
            .unwrap_or(0);
    }
    let (width_pt, height_pt) = pages
        .values()
        .next()
        .and_then(|id| document.get_dictionary(*id).ok())
        .and_then(|page| page.get(b"MediaBox").ok())
        .and_then(|media| media.as_array().ok())
        .map(|media| {
            let number = |at: usize| {
                media
                    .get(at)
                    .and_then(|n| n.as_float().ok())
                    .map_or(0.0, f64::from)
            };
            (number(2) - number(0), number(3) - number(1))
        })
        .unwrap_or((0.0, 0.0));
    #[cfg(target_os = "macos")]
    let text = mac::pdf_text(path).chars().take(PROBE_TEXT_CHARS).collect();
    #[cfg(not(target_os = "macos"))]
    let text = pdf_text(&document).chars().take(PROBE_TEXT_CHARS).collect();
    Ok(PdfProbe {
        pages: pages.len() as u32,
        bytes: bytes.min(u64::from(u32::MAX)) as u32,
        content_bytes: content_bytes.min(u32::MAX as usize) as u32,
        width_pt,
        height_pt,
        text,
    })
}

/// `probe_pdf` for the print oracle helper.
#[cfg(all(target_os = "macos", feature = "print-oracle"))]
pub(crate) fn probe_pdf_for_oracle(path: &Path) -> Result<PdfProbe, String> {
    probe_pdf(path)
}

/// The whole text of the PDF at `path` as PDFKit reads it, for the print oracle helper.
#[cfg(all(target_os = "macos", feature = "print-oracle"))]
pub(crate) fn pdf_text_for_oracle(path: &Path) -> String {
    mac::pdf_text(path)
}

/// The text of a PDF's pages read through each font's `ToUnicode` map: the strings its pages show, in order, a line per
/// text object.
#[cfg(all(
    not(target_os = "macos"),
    any(test, debug_assertions, feature = "print-oracle")
))]
fn pdf_text(document: &lopdf::Document) -> String {
    let mut text = String::new();
    for page in document.get_pages().values() {
        let maps: HashMap<Vec<u8>, UnicodeMap> = document
            .get_page_fonts(*page)
            .map(|fonts| {
                fonts
                    .into_iter()
                    .map(|(name, font)| (name, unicode_map(document, font)))
                    .collect()
            })
            .unwrap_or_default();
        let Ok(content) = document.get_and_decode_page_content(*page) else {
            continue;
        };
        let mut font: Option<&UnicodeMap> = None;
        for operation in &content.operations {
            match operation.operator.as_str() {
                "Tf" => {
                    font = operation
                        .operands
                        .first()
                        .and_then(|name| name.as_name().ok())
                        .and_then(|name| maps.get(name))
                }
                "Tj" | "TJ" | "'" | "\"" => {
                    for operand in &operation.operands {
                        show(&mut text, font, operand);
                    }
                }
                "ET" => text.push('\n'),
                _ => {}
            }
        }
    }
    text
}

/// A font's codes (`width` bytes each) and the text each stands for.
#[cfg(all(
    not(target_os = "macos"),
    any(test, debug_assertions, feature = "print-oracle")
))]
#[derive(Default)]
struct UnicodeMap {
    width: usize,
    codes: HashMap<u32, String>,
}

#[cfg(all(
    not(target_os = "macos"),
    any(test, debug_assertions, feature = "print-oracle")
))]
fn show(text: &mut String, font: Option<&UnicodeMap>, operand: &lopdf::Object) {
    let Some(font) = font.filter(|font| font.width > 0) else {
        return;
    };
    match operand {
        lopdf::Object::String(bytes, _) => {
            for code in bytes.chunks(font.width) {
                let code = code.iter().fold(0u32, |n, &b| (n << 8) | u32::from(b));
                if let Some(chars) = font.codes.get(&code) {
                    text.push_str(chars);
                }
            }
        }
        lopdf::Object::Array(items) => {
            for item in items {
                show(text, Some(font), item);
            }
        }
        _ => {}
    }
}

#[cfg(all(
    not(target_os = "macos"),
    any(test, debug_assertions, feature = "print-oracle")
))]
fn unicode_map(document: &lopdf::Document, font: &lopdf::Dictionary) -> UnicodeMap {
    font.get_deref(b"ToUnicode", document)
        .ok()
        .and_then(|object| object.as_stream().ok())
        .map(|stream| {
            parse_unicode_map(&String::from_utf8_lossy(
                &stream
                    .decompressed_content()
                    .unwrap_or_else(|_| stream.content.clone()),
            ))
        })
        .unwrap_or_default()
}

/// A `ToUnicode` CMap's `bfchar` and `bfrange` entries (a range's destination counts up from its first, or is a list).
#[cfg(all(
    not(target_os = "macos"),
    any(test, debug_assertions, feature = "print-oracle")
))]
fn parse_unicode_map(cmap: &str) -> UnicodeMap {
    fn hex(token: &str) -> Option<Vec<u8>> {
        let digits = token.strip_prefix('<')?.strip_suffix('>')?;
        (0..digits.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(digits.get(i..i + 2)?, 16).ok())
            .collect()
    }
    fn code(bytes: &[u8]) -> u32 {
        bytes.iter().fold(0u32, |n, &b| (n << 8) | u32::from(b))
    }
    fn utf16(bytes: &[u8], plus: u16) -> String {
        let mut units: Vec<u16> = bytes
            .chunks(2)
            .map(|pair| u16::from_be_bytes([pair[0], *pair.get(1).unwrap_or(&0)]))
            .collect();
        if let Some(last) = units.last_mut() {
            *last = last.wrapping_add(plus);
        }
        String::from_utf16_lossy(&units)
    }
    let spaced = cmap
        .replace('<', " <")
        .replace('>', "> ")
        .replace('[', " [ ")
        .replace(']', " ] ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    let mut map = UnicodeMap::default();
    let mut i = 0;
    while i < tokens.len() {
        match tokens[i] {
            "beginbfchar" => {
                i += 1;
                while i + 1 < tokens.len() && tokens[i] != "endbfchar" {
                    if let (Some(source), Some(target)) = (hex(tokens[i]), hex(tokens[i + 1])) {
                        map.width = source.len();
                        map.codes.insert(code(&source), utf16(&target, 0));
                    }
                    i += 2;
                }
            }
            "beginbfrange" => {
                i += 1;
                while i + 2 < tokens.len() && tokens[i] != "endbfrange" {
                    let (Some(low), Some(high)) = (hex(tokens[i]), hex(tokens[i + 1])) else {
                        i += 1;
                        continue;
                    };
                    map.width = low.len();
                    let (low, high) = (code(&low), code(&high));
                    if tokens[i + 2] == "[" {
                        let mut at = i + 3;
                        let mut n = low;
                        while at < tokens.len() && tokens[at] != "]" {
                            if let Some(target) = hex(tokens[at]) {
                                map.codes.insert(n, utf16(&target, 0));
                            }
                            n += 1;
                            at += 1;
                        }
                        i = at + 1;
                    } else {
                        if let Some(target) = hex(tokens[i + 2]) {
                            for n in low..=high.min(low.saturating_add(0xFFFF)) {
                                map.codes.insert(n, utf16(&target, (n - low) as u16));
                            }
                        }
                        i += 3;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    map
}

/// The WKWebView PDF of `html`, for the print oracle helper that services the main queue itself.
#[cfg(all(target_os = "macos", feature = "print-oracle"))]
pub(crate) fn wkwebview_oracle_pdf(html: &str) -> Result<Vec<u8>, String> {
    mac::make_pdf(html)
}

/// The system print sheet (UIPrintInteractionController) for the PDF at `path`, until it is dismissed or finished:
/// true when the job was sent, false when the person cancelled or the app took the sheet down. UIKit reads the
/// file itself, so the PDF is never held in memory a second time.
#[cfg(target_os = "ios")]
fn platform_print(
    path: &Path,
    form: &str,
    _window: Option<String>,
    request: PreviewRequest,
) -> Result<bool, String> {
    ios_print::present(path.to_path_buf(), print_job_name(form), request)
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    all(windows, target_env = "msvc"),
    target_os = "linux"
)))]
fn platform_print(
    _path: &Path,
    _form: &str,
    _window: Option<String>,
    _request: PreviewRequest,
) -> Result<bool, String> {
    Err("Print and Save as PDF are not supported on this platform.".to_owned())
}

/// The PDF has one A4 page per sheet: what the printer gets and what the file holds are the same pages.
#[cfg(all(windows, target_env = "msvc", test))]
fn check_a4(bytes: &[u8], sheets: u32) -> Result<(), String> {
    let document =
        lopdf::Document::load_mem(bytes).map_err(|error| format!("Not a PDF: {error}"))?;
    let pages = document.get_pages();
    if pages.len() as u32 != sheets {
        return Err(format!(
            "A page did not come out as A4: {} pages for {sheets} sheets.",
            pages.len()
        ));
    }
    for id in pages.values() {
        let size = document
            .get_dictionary(*id)
            .ok()
            .and_then(|page| page.get(b"MediaBox").ok())
            .and_then(|media| media.as_array().ok())
            .map(|media| {
                let at = |i: usize| {
                    media
                        .get(i)
                        .and_then(|n| n.as_float().ok())
                        .map_or(0.0, f64::from)
                };
                (at(2) - at(0), at(3) - at(1))
            })
            .unwrap_or((0.0, 0.0));
        let (width, height) = (f64::from(PAPER_WIDTH_PT), f64::from(PAPER_HEIGHT_PT));
        if (size.0 - width).abs() > 1.5 || (size.1 - height).abs() > 1.5 {
            return Err(format!(
                "A page did not come out as A4: {:.1} x {:.1} pt.",
                size.0, size.1
            ));
        }
    }
    Ok(())
}

/// Pure, cross-platform policy helpers for Linux GTK printing so every decision (paper orientation,
/// parent window selection, raster print cancel/error mapping, premultiplied RGBA -> Cairo ARGB32
/// conversion, and dialog revocation tracking) is unit-tested on every host OS.
#[cfg(any(target_os = "linux", test))]
mod linux_print_policy {
    use super::{PAPER_HEIGHT_PT, PAPER_WIDTH_PT};

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub(super) enum PaperChoice {
        A4Portrait,
        A4Landscape,
        Custom { width_pt: f64, height_pt: f64 },
    }

    pub(super) fn classify_paper(width_pt: f64, height_pt: f64) -> PaperChoice {
        let portrait = (width_pt - f64::from(PAPER_WIDTH_PT)).abs() < 0.5
            && (height_pt - f64::from(PAPER_HEIGHT_PT)).abs() < 0.5;
        if portrait {
            return PaperChoice::A4Portrait;
        }
        let landscape = (width_pt - f64::from(PAPER_HEIGHT_PT)).abs() < 0.5
            && (height_pt - f64::from(PAPER_WIDTH_PT)).abs() < 0.5;
        if landscape {
            return PaperChoice::A4Landscape;
        }
        PaperChoice::Custom {
            width_pt,
            height_pt,
        }
    }

    #[derive(Clone, Copy)]
    pub(super) struct WindowCandidate<'a> {
        pub widget_name: &'a str,
        pub title: Option<&'a str>,
        pub is_secondary: bool,
        pub is_active: bool,
        pub is_visible: bool,
    }

    fn strip_title_suffix(title: &str) -> &str {
        for sep in [" — ", " – ", " - ", " · "] {
            if let Some((head, _)) = title.split_once(sep) {
                return head.trim();
            }
        }
        title.trim()
    }

    /// Chooses the best parent window index for a Linux print/save dialog:
    /// 1) exact `widget_name` match on `window_id`,
    /// 2) visible window whose title matches `preview_title` (exact or form prefix),
    /// 3) visible secondary (`nsh-window`) window (active first),
    /// 4) active window, then any visible window.
    pub(super) fn pick_parent_window_index(
        windows: &[WindowCandidate<'_>],
        window_id: Option<&str>,
        preview_title: &str,
    ) -> Option<usize> {
        if let Some(id) = window_id.filter(|id| !id.is_empty())
            && let Some(idx) = windows
                .iter()
                .position(|w| w.is_visible && w.widget_name == id)
        {
            return Some(idx);
        }
        let wanted = preview_title.trim();
        let wanted_head = strip_title_suffix(wanted);
        if !wanted.is_empty() {
            if let Some(idx) = windows
                .iter()
                .position(|w| w.is_visible && w.title.is_some_and(|t| t.trim() == wanted))
            {
                return Some(idx);
            }
            if !wanted_head.is_empty()
                && let Some(idx) = windows.iter().position(|w| {
                    w.is_visible
                        && w.is_secondary
                        && w.title
                            .is_some_and(|t| strip_title_suffix(t) == wanted_head)
                })
            {
                return Some(idx);
            }
        }
        if let Some(idx) = windows
            .iter()
            .position(|w| w.is_visible && w.is_secondary && w.is_active)
        {
            return Some(idx);
        }
        if let Some(idx) = windows.iter().position(|w| w.is_visible && w.is_secondary) {
            return Some(idx);
        }
        windows
            .iter()
            .position(|w| w.is_active)
            .or_else(|| windows.iter().position(|w| w.is_visible))
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub(super) enum RasterOutcome {
        Apply,
        InProgress,
        Cancel,
        Error(String),
    }

    pub(super) fn raster_operation_printed(
        outcome: RasterOutcome,
        paint_error: Option<String>,
        live: bool,
    ) -> Result<bool, String> {
        match outcome {
            RasterOutcome::Cancel => Ok(false),
            RasterOutcome::Error(message) => Err(message),
            RasterOutcome::Apply | RasterOutcome::InProgress => {
                if let Some(error) = paint_error {
                    return Err(error);
                }
                Ok(live)
            }
        }
    }

    /// One rasterized page in Cairo's native-endian premultiplied ARGB32 pixel format.
    pub(super) struct LinuxRasterPage {
        pub width: i32,
        pub height: i32,
        pub stride: i32,
        pub argb32: Vec<u8>,
    }

    impl LinuxRasterPage {
        /// Converts premultiplied RGBA bytes (from `bir_sheet::raster`) to Cairo ARGB32 in place.
        pub(super) fn from_premultiplied_rgba(
            mut rgba: Vec<u8>,
            width_px: u32,
            height_px: u32,
        ) -> Result<Self, String> {
            let expected = (width_px as usize)
                .checked_mul(height_px as usize)
                .and_then(|px| px.checked_mul(4))
                .ok_or_else(|| "The raster print page dimensions overflowed.".to_owned())?;
            if rgba.len() != expected {
                return Err("The raster print page has an unexpected byte length.".to_owned());
            }
            let width = i32::try_from(width_px)
                .map_err(|_| "The raster print page is too wide.".to_owned())?;
            let height = i32::try_from(height_px)
                .map_err(|_| "The raster print page is too tall.".to_owned())?;
            let stride = width
                .checked_mul(4)
                .ok_or_else(|| "The raster print page stride overflowed.".to_owned())?;
            for px in rgba.as_chunks_mut::<4>().0 {
                let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
                if cfg!(target_endian = "little") {
                    px[0] = b;
                    px[1] = g;
                    px[2] = r;
                    px[3] = a;
                } else {
                    px[0] = a;
                    px[1] = r;
                    px[2] = g;
                    px[3] = b;
                }
            }
            Ok(Self {
                width,
                height,
                stride,
                argb32: rgba,
            })
        }
    }

    /// Tracks active Linux dialogs by `PreviewRequest` id so revocation dismisses only dialogs
    /// belonging to that revoked preview.
    pub(super) struct DialogRegistry<H> {
        next_token: u64,
        entries: Vec<(u64, String, H)>,
    }

    impl<H> Default for DialogRegistry<H> {
        fn default() -> Self {
            Self {
                next_token: 1,
                entries: Vec::new(),
            }
        }
    }

    impl<H> DialogRegistry<H> {
        pub(super) fn register(&mut self, request_id: String, handle: H) -> u64 {
            let token = self.next_token;
            self.next_token = self.next_token.wrapping_add(1).max(1);
            self.entries.push((token, request_id, handle));
            token
        }

        pub(super) fn remove(&mut self, token: u64) -> Option<H> {
            let pos = self.entries.iter().position(|(t, _, _)| *t == token)?;
            Some(self.entries.swap_remove(pos).2)
        }

        pub(super) fn take_for_request(&mut self, request_id: &str) -> Vec<H> {
            let mut taken = Vec::new();
            let mut i = 0;
            while i < self.entries.len() {
                if self.entries[i].1 == request_id {
                    taken.push(self.entries.swap_remove(i).2);
                } else {
                    i += 1;
                }
            }
            taken
        }
    }
}

/// The Linux half: GTK printing on GTK's main thread. Print shows GTK's Unix print dialog over the preview window.
/// A printer that accepts PDF receives the committed sheet's native PDF file directly; one that does not receives
/// native raster pages through GtkPrintOperation draw-page. The direct seams used by the proof binary choose the
/// same two paths without a dialog. Callers are worker threads (`blocking`), never the main thread, which would wait
/// on itself. A run without GTK (headless tests) answers with a sentence instead of waiting.
#[cfg(target_os = "linux")]
mod linux_print {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use gtk4::{self as gtk, gio, glib, prelude::*};

    use super::linux_print_policy::{
        DialogRegistry, LinuxRasterPage, PaperChoice, RasterOutcome, WindowCandidate,
        classify_paper, pick_parent_window_index, raster_operation_printed,
    };

    /// One print job at a time.
    static ONE: Mutex<()> = Mutex::new(());

    type Answer<T> = mpsc::Sender<Result<T, String>>;

    enum ActiveDialog {
        Window(glib::WeakRef<gtk::Window>),
        Cancellable(gio::Cancellable),
    }

    impl ActiveDialog {
        fn dismiss(self) {
            match self {
                Self::Window(weak) => {
                    if let Some(window) = weak.upgrade() {
                        window.close();
                    }
                }
                Self::Cancellable(cancellable) => cancellable.cancel(),
            }
        }
    }

    struct PendingRasterPrint {
        settings: gtk::PrintSettings,
        setup: gtk::PageSetup,
        parent: gtk::Window,
        title: String,
        answer: Rc<dyn Fn(Result<bool, String>)>,
    }

    thread_local! {
        static ACTIVE_DIALOGS: RefCell<DialogRegistry<ActiveDialog>> = RefCell::new(DialogRegistry::default());
        static NEXT_RASTER_JOB: RefCell<u64> = const { RefCell::new(1) };
        static PENDING_RASTER: RefCell<HashMap<u64, PendingRasterPrint>> = RefCell::new(HashMap::new());
    }

    /// Dismisses any open GTK print or save dialog belonging to `request_id` (on lock, sign-out,
    /// taxpayer switch, or route leave).
    pub(super) fn dismiss_for_request(request_id: &str) {
        if !gtk::is_initialized() {
            return;
        }
        let id = request_id.to_owned();
        glib::MainContext::default().invoke(move || {
            let dialogs = ACTIVE_DIALOGS.with(|reg| reg.borrow_mut().take_for_request(&id));
            for dialog in dialogs {
                dialog.dismiss();
            }
        });
    }

    /// Runs `job` on GTK's main thread and waits for what it sends, at most `limit`.
    fn on_main<T: Send + 'static>(
        limit: Option<Duration>,
        job: impl FnOnce(Answer<T>) + Send + 'static,
    ) -> Result<T, String> {
        if !gtk::is_initialized() {
            return Err(
                "Print and Save as PDF need the app's window, which this run does not have."
                    .to_owned(),
            );
        }
        let (tx, rx) = mpsc::channel();
        glib::MainContext::default().invoke(move || job(tx));
        match limit {
            Some(limit) => rx
                .recv_timeout(limit)
                .map_err(|_| "The print job did not finish in time.".to_owned())?,
            None => rx
                .recv()
                .map_err(|_| "The print job ended without an answer.".to_owned())?,
        }
    }

    /// Sends `answer` once, whichever of the job's callbacks comes first.
    fn once<T: 'static>(tx: Answer<T>) -> impl Fn(Result<T, String>) + Clone + 'static {
        let tx = Rc::new(RefCell::new(Some(tx)));
        move |answer| {
            if let Some(tx) = tx.borrow_mut().take() {
                let _ = tx.send(answer);
            }
        }
    }

    /// A4 portrait, A4 landscape, or custom paper with no margins: the paper of the page rule.
    fn page_setup(width_pt: f64, height_pt: f64) -> gtk::PageSetup {
        let setup = gtk::PageSetup::new();
        match classify_paper(width_pt, height_pt) {
            PaperChoice::A4Portrait => {
                let paper = gtk::PaperSize::new(Some(gtk::PAPER_NAME_A4));
                setup.set_paper_size(&paper);
                setup.set_orientation(gtk::PageOrientation::Portrait);
            }
            PaperChoice::A4Landscape => {
                let paper = gtk::PaperSize::new(Some(gtk::PAPER_NAME_A4));
                setup.set_paper_size(&paper);
                setup.set_orientation(gtk::PageOrientation::Landscape);
            }
            PaperChoice::Custom {
                width_pt,
                height_pt,
            } => {
                let paper = gtk::PaperSize::new_custom(
                    "ebirforms-sheet",
                    "Committed sheet",
                    width_pt,
                    height_pt,
                    gtk::Unit::Points,
                );
                setup.set_paper_size(&paper);
                setup.set_orientation(gtk::PageOrientation::Portrait);
            }
        }
        setup.set_top_margin(0.0, gtk::Unit::Points);
        setup.set_bottom_margin(0.0, gtk::Unit::Points);
        setup.set_left_margin(0.0, gtk::Unit::Points);
        setup.set_right_margin(0.0, gtk::Unit::Points);
        setup
    }

    /// The preview window a print or save dialog belongs over, falling back to the front window.
    fn parent_window(window_id: Option<&str>, preview_title: &str) -> Option<gtk::Window> {
        let toplevels: Vec<gtk::Window> = gtk::Window::list_toplevels()
            .iter()
            .filter_map(|w| w.clone().downcast::<gtk::Window>().ok())
            .collect();
        let meta: Vec<(glib::GString, Option<glib::GString>, bool, bool, bool)> = toplevels
            .iter()
            .map(|w| {
                (
                    w.widget_name(),
                    w.title(),
                    w.has_css_class("nsh-window"),
                    w.is_active(),
                    w.is_visible(),
                )
            })
            .collect();
        let candidates: Vec<WindowCandidate<'_>> = meta
            .iter()
            .map(
                |(widget_name, title, is_secondary, is_active, is_visible)| WindowCandidate {
                    widget_name: widget_name.as_str(),
                    title: title.as_deref(),
                    is_secondary: *is_secondary,
                    is_active: *is_active,
                    is_visible: *is_visible,
                },
            )
            .collect();
        pick_parent_window_index(&candidates, window_id, preview_title)
            .and_then(|idx| toplevels.get(idx).cloned())
    }

    /// The PNG bytes of one preview picture (`SheetImage` is a data URI), used by the proof seam.
    fn png_bytes(src: &str) -> Result<Vec<u8>, String> {
        use base64::Engine as _;
        let data = src
            .strip_prefix("data:image/png;base64,")
            .ok_or("The raster print page is not a PNG data URI.")?;
        base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|error| format!("The raster print page is not valid base64: {error}"))
    }

    /// One straight-alpha RGBA pixel as cairo's native-endian premultiplied ARGB32 bytes.
    fn cairo_pixel(r: u8, g: u8, b: u8, a: u8) -> [u8; 4] {
        let multiply = |channel: u8| ((u16::from(channel) * u16::from(a) + 127) / 255) as u8;
        let (r, g, b) = (multiply(r), multiply(g), multiply(b));
        if cfg!(target_endian = "little") {
            [b, g, r, a]
        } else {
            [a, r, g, b]
        }
    }

    /// A PNG as a cairo image surface (used by the proof seam).
    fn cairo_surface_from_png(png: &[u8]) -> Result<gtk::cairo::ImageSurface, String> {
        let mut decoder = png::Decoder::new(png);
        decoder.set_transformations(
            png::Transformations::EXPAND
                | png::Transformations::STRIP_16
                | png::Transformations::ALPHA,
        );
        let mut reader = decoder
            .read_info()
            .map_err(|error| format!("The raster print page could not be decoded: {error}"))?;
        let size = reader.output_buffer_size();
        let mut decoded = vec![0; size];
        let frame = reader
            .next_frame(&mut decoded)
            .map_err(|error| format!("The raster print page could not be decoded: {error}"))?;
        let decoded = &decoded[..frame.buffer_size()];
        let width = frame.width as usize;
        let height = frame.height as usize;
        let mut pixels = Vec::with_capacity(width * height * 4);
        let mut push =
            |r: u8, g: u8, b: u8, a: u8| pixels.extend_from_slice(&cairo_pixel(r, g, b, a));
        match frame.color_type {
            png::ColorType::Rgba => {
                for px in decoded.chunks_exact(4) {
                    push(px[0], px[1], px[2], px[3]);
                }
            }
            png::ColorType::Rgb => {
                for px in decoded.chunks_exact(3) {
                    push(px[0], px[1], px[2], 255);
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for px in decoded.chunks_exact(2) {
                    push(px[0], px[0], px[0], px[1]);
                }
            }
            png::ColorType::Grayscale => {
                for &px in decoded {
                    push(px, px, px, 255);
                }
            }
            png::ColorType::Indexed => {
                return Err("The raster print page stayed indexed after expansion.".to_owned());
            }
        }
        if pixels.len() != width * height * 4 {
            return Err("The raster print page decoded to the wrong size.".to_owned());
        }
        let stride = i32::try_from(width * 4).map_err(|_| "The raster print page is too wide.")?;
        gtk::cairo::ImageSurface::create_for_data(
            pixels,
            gtk::cairo::Format::ARgb32,
            frame.width as i32,
            frame.height as i32,
            stride,
        )
        .map_err(|error| {
            format!("The raster print page could not be made into a cairo surface: {error}")
        })
    }

    fn cairo_surface_from_argb32(
        page: LinuxRasterPage,
    ) -> Result<gtk::cairo::ImageSurface, String> {
        gtk::cairo::ImageSurface::create_for_data(
            page.argb32,
            gtk::cairo::Format::ARgb32,
            page.width,
            page.height,
            page.stride,
        )
        .map_err(|error| {
            format!("The raster print page could not be made into a cairo surface: {error}")
        })
    }

    /// The preview pictures as cairo surfaces, in page order (proof seam).
    fn raster_surfaces(
        images: &[super::SheetImage],
    ) -> Result<Vec<gtk::cairo::ImageSurface>, String> {
        images
            .iter()
            .map(|image| cairo_surface_from_png(&png_bytes(&image.src)?))
            .collect()
    }

    /// Prints pre-built cairo surfaces without another printer choice. Returns `Ok(false)` when
    /// GTK reports `Cancel` or the preview was revoked.
    fn print_raster_surfaces(
        surfaces: Vec<gtk::cairo::ImageSurface>,
        settings: gtk::PrintSettings,
        setup: gtk::PageSetup,
        parent: Option<gtk::Window>,
        title: String,
        request: Option<&super::PreviewRequest>,
    ) -> Result<bool, String> {
        if surfaces.is_empty() {
            return Err("The raster print pages are empty.".to_owned());
        }
        if let Some(req) = request
            && !req.is_live()
        {
            return Ok(false);
        }
        let operation = gtk::PrintOperation::new();
        operation.set_job_name(&title);
        operation.set_n_pages(surfaces.len() as i32);
        operation.set_print_settings(Some(&settings));
        operation.set_default_page_setup(Some(&setup));
        operation.set_use_full_page(true);
        operation.set_unit(gtk::Unit::Points);
        let surfaces = Rc::new(surfaces);
        let paint_error = Rc::new(RefCell::new(None::<String>));
        let capture_error = paint_error.clone();
        operation.connect_draw_page(move |_, context, page| {
            let Some(surface) = surfaces.get(usize::try_from(page).unwrap_or(usize::MAX)) else {
                *capture_error.borrow_mut() =
                    Some("GTK asked for a raster page that does not exist.".to_owned());
                return;
            };
            let cairo = context.cairo_context();
            let width = f64::from(surface.width());
            let height = f64::from(surface.height());
            if width <= 0.0 || height <= 0.0 {
                *capture_error.borrow_mut() = Some("A raster print page has no pixels.".to_owned());
                return;
            }
            let scale = (context.width() / width).min(context.height() / height);
            if !scale.is_finite() || scale <= 0.0 {
                *capture_error.borrow_mut() =
                    Some("GTK gave the raster page no room to print.".to_owned());
                return;
            }
            let left = ((context.width() - width * scale) / 2.0).max(0.0);
            let top = ((context.height() - height * scale) / 2.0).max(0.0);
            if cairo.save().is_err() {
                *capture_error.borrow_mut() =
                    Some("The raster print page state could not be saved.".to_owned());
                return;
            }
            cairo.translate(left, top);
            cairo.scale(scale, scale);
            let result = cairo
                .set_source_surface(surface, 0.0, 0.0)
                .map_err(|error| format!("The raster print page could not be selected: {error}"))
                .and_then(|_| {
                    cairo.paint().map_err(|error| {
                        format!("The raster print page could not be painted: {error}")
                    })
                });
            if let Err(error) = result {
                let mut slot = capture_error.borrow_mut();
                if slot.is_none() {
                    *slot = Some(error);
                }
            }
            let _ = cairo.restore();
        });
        let outcome = match operation.run(gtk::PrintOperationAction::Print, parent.as_ref()) {
            Ok(gtk::PrintOperationResult::Apply) => RasterOutcome::Apply,
            Ok(gtk::PrintOperationResult::InProgress) => RasterOutcome::InProgress,
            Ok(gtk::PrintOperationResult::Cancel) => RasterOutcome::Cancel,
            Ok(_) => RasterOutcome::Error("The raster pages could not be printed.".to_owned()),
            Err(error) => {
                RasterOutcome::Error(format!("The raster pages could not be printed: {error}"))
            }
        };
        let live = request.is_none_or(|req| req.is_live());
        raster_operation_printed(outcome, paint_error.borrow_mut().take(), live)
    }

    /// Every printer after a waited enumeration. CUPS printers appear asynchronously; `wait` lets GTK finish that
    /// round before the caller chooses. This runs on GTK's main thread, as `enumerate_printers` requires.
    fn printers() -> Vec<gtk::Printer> {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let copy = seen.clone();
        // GTK calls this on the main thread; the guard makes the binding's thread-safe
        // closure bound explicit and would panic if it were ever touched elsewhere.
        let guarded = glib::thread_guard::ThreadGuard::new(copy);
        gtk::enumerate_printers(
            move |printer| {
                guarded.get_ref().borrow_mut().push(printer.clone());
                false
            },
            true,
        );
        let out = seen.borrow().clone();
        out
    }

    /// The printers GTK sees, as proof-readable lines (`name`, whether virtual, whether PDF is accepted).
    pub(super) fn printer_lines() -> Result<Vec<String>, String> {
        on_main(Some(Duration::from_secs(10)), move |tx| {
            let lines = printers()
                .iter()
                .map(|printer| {
                    format!(
                        "{}\tvirtual={}\taccepts_pdf={}",
                        printer.name(),
                        printer.is_virtual(),
                        printer.accepts_pdf()
                    )
                })
                .collect();
            let _ = tx.send(Ok(lines));
        })
    }

    /// The direct printer path of `print_pdf`, without the dialog, for the machine's print-spooler proof:
    /// the same GtkPrintJob + source-file path the dialog uses when the printer accepts PDF.
    pub(super) fn print_pdf_direct(
        path: PathBuf,
        form: &str,
        printer_name: Option<String>,
        output_uri: Option<String>,
    ) -> Result<(), String> {
        let title = super::print_job_name(form);
        on_main(Some(Duration::from_secs(30)), move |tx| {
            let answer = once(tx);
            let all = printers();
            let printer = if let Some(name) = printer_name.as_deref() {
                all.iter().find(|printer| printer.name() == name).cloned()
            } else {
                all.iter()
                    .find(|printer| printer.is_virtual() && printer.accepts_pdf())
                    .cloned()
            };
            let Some(printer) = printer else {
                return answer(Err(match printer_name {
                    Some(name) => format!("GTK does not list the printer {name}."),
                    None => "GTK's Print to File printer is not there.".to_owned(),
                }));
            };
            if !printer.accepts_pdf() {
                return answer(Err(format!(
                    "The printer {} does not accept PDF.",
                    printer.name()
                )));
            }
            let settings = gtk::PrintSettings::new();
            settings.set_scale(100.0);
            settings.set_printer(&printer.name());
            settings.set(gtk::PRINT_SETTINGS_OUTPUT_FILE_FORMAT, Some("pdf"));
            if let Some(uri) = output_uri.as_deref() {
                settings.set(gtk::PRINT_SETTINGS_OUTPUT_URI, Some(uri));
            }
            let job = gtk::PrintJob::new(
                &title,
                &printer,
                &settings,
                &page_setup(
                    f64::from(super::PAPER_WIDTH_PT),
                    f64::from(super::PAPER_HEIGHT_PT),
                ),
            );
            if let Err(error) = job.set_source_file(&path) {
                return answer(Err(format!(
                    "The PDF could not be given to the printer: {error}"
                )));
            }
            let keep = Rc::new(RefCell::new(Some(job.clone())));
            let release = keep.clone();
            job.send(move |_, result| {
                release.borrow_mut().take();
                answer(
                    result
                        .map(|_| true)
                        .map_err(|error| format!("The PDF could not be printed: {error}")),
                );
            });
        })
        .map(|_| ())
    }

    /// The direct raster path of `print_pdf`, without the dialog, for the machine's fallback proof:
    /// the same GtkPrintOperation draw-page painting a printer that does not accept PDF gets after
    /// the dialog, forced here so the fallback itself is proved.
    pub(super) fn print_raster_direct(
        images: Vec<super::SheetImage>,
        form: &str,
        printer_name: &str,
    ) -> Result<(), String> {
        let title = super::print_job_name(form);
        let printer_name = printer_name.to_owned();
        on_main(Some(Duration::from_secs(30)), move |tx| {
            let answer = once(tx);
            let all = printers();
            let Some(printer) = all
                .iter()
                .find(|printer| printer.name() == printer_name)
                .cloned()
            else {
                return answer(Err(format!(
                    "GTK does not list the printer {printer_name}."
                )));
            };
            let settings = gtk::PrintSettings::new();
            settings.set_scale(100.0);
            settings.set_printer(&printer.name());
            let surfaces = match raster_surfaces(&images) {
                Ok(surfaces) => surfaces,
                Err(error) => return answer(Err(error)),
            };
            answer(print_raster_surfaces(
                surfaces,
                settings,
                page_setup(
                    f64::from(super::PAPER_WIDTH_PT),
                    f64::from(super::PAPER_HEIGHT_PT),
                ),
                None,
                title,
                None,
            ));
        })
        .map(|_| ())
    }

    /// Shows GTK's Save as PDF dialog parented over the preview window, with a `gio::Cancellable`
    /// registered against `request` so lock, sign-out, taxpayer switch, or route leave dismisses it.
    pub(super) fn save_path(
        dialog_spec: super::SaveDialog,
        window_id: Option<String>,
        preview_title: String,
        request: super::PreviewRequest,
    ) -> Result<Option<PathBuf>, String> {
        on_main(None, move |tx| {
            let answer = once(tx);
            if !request.is_live() {
                return answer(Ok(None));
            }
            let parent = parent_window(window_id.as_deref(), &preview_title);
            let dialog = gtk::FileDialog::builder().modal(true).build();
            if let Some(title) = dialog_spec.title.as_deref() {
                dialog.set_title(title);
            }
            if let Some(label) = dialog_spec.button_label.as_deref() {
                dialog.set_accept_label(Some(label));
            }
            if let Some(directory) = dialog_spec.directory.as_ref() {
                dialog.set_initial_folder(Some(&gio::File::for_path(directory)));
            }
            if let Some(name) = dialog_spec.file_name.as_deref() {
                dialog.set_initial_name(Some(name));
            }
            let filters: Vec<gtk::FileFilter> = dialog_spec
                .filters
                .iter()
                .map(|filter| {
                    let shown = gtk::FileFilter::new();
                    shown.set_name(Some(&filter.name));
                    for extension in &filter.extensions {
                        shown.add_suffix(extension);
                    }
                    shown
                })
                .collect();
            if let Some(first) = filters.first() {
                let list = gio::ListStore::new::<gtk::FileFilter>();
                list.extend_from_slice(&filters);
                dialog.set_filters(Some(&list));
                dialog.set_default_filter(Some(first));
            }
            let cancellable = gio::Cancellable::new();
            let token = ACTIVE_DIALOGS.with(|reg| {
                reg.borrow_mut().register(
                    request.id.clone(),
                    ActiveDialog::Cancellable(cancellable.clone()),
                )
            });
            if !request.is_live() {
                ACTIVE_DIALOGS.with(|reg| reg.borrow_mut().remove(token));
                return answer(Ok(None));
            }
            let req = request.clone();
            dialog.save(parent.as_ref(), Some(&cancellable), move |result| {
                ACTIVE_DIALOGS.with(|reg| reg.borrow_mut().remove(token));
                if !req.is_live() {
                    return answer(Ok(None));
                }
                match result {
                    Ok(file) => answer(Ok(file.path())),
                    Err(err)
                        if err.matches(gtk::DialogError::Dismissed)
                            || err.matches(gtk::DialogError::Cancelled)
                            || err.matches(gio::IOErrorEnum::Cancelled) =>
                    {
                        answer(Ok(None))
                    }
                    Err(err) => answer(Err(err.to_string())),
                }
            });
        })
    }

    /// Prints the PDF at `path` through GTK's Unix print dialog. A printer that accepts PDF (including GTK's Print to
    /// File and a CUPS PDF queue) gets the file itself through GtkPrintJob, so vector text survives unchanged. Other
    /// printers get the raster pages in the same print choice, rasterized off the main thread directly to ARGB32
    /// and painted by draw-page. Revoking `request` closes the dialog and stops submission.
    #[allow(deprecated)] // gtk4-rs gives PrintUnixDialog no non-deprecated response signal replacement.
    pub(super) fn print_pdf(
        path: PathBuf,
        width_pt: f64,
        height_pt: f64,
        form: &str,
        window_id: Option<String>,
        preview_title: String,
        request: super::PreviewRequest,
        pages: Vec<bir_sheet::PageOps>,
    ) -> Result<bool, String> {
        let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if !request.is_live() {
            return Ok(false);
        }
        let title = super::print_job_name(form);
        let pages = Arc::new(Mutex::new(Some(pages)));
        on_main(None, move |tx| {
            let answer = once(tx);
            if !request.is_live() {
                return answer(Ok(false));
            }
            let Some(parent) = parent_window(window_id.as_deref(), &preview_title) else {
                return answer(Err(
                    "There is no window to show the print dialog over.".to_owned()
                ));
            };
            let dialog = gtk::PrintUnixDialog::new(Some(&title), Some(&parent));
            let initial = gtk::PrintSettings::new();
            initial.set_scale(100.0);
            dialog.set_settings(Some(&initial));
            let sheet_setup = page_setup(width_pt, height_pt);
            dialog.set_page_setup(&sheet_setup);
            let token = ACTIVE_DIALOGS.with(|reg| {
                reg.borrow_mut().register(
                    request.id.clone(),
                    ActiveDialog::Window(dialog.upcast_ref::<gtk::Window>().downgrade()),
                )
            });
            if !request.is_live() {
                ACTIVE_DIALOGS.with(|reg| reg.borrow_mut().remove(token));
                dialog.close();
                return answer(Ok(false));
            }
            let accepted = Rc::new(Cell::new(false));
            let accepted_destroy = accepted.clone();
            let answer_destroy = answer.clone();
            dialog.connect_destroy(move |_| {
                ACTIVE_DIALOGS.with(|reg| reg.borrow_mut().remove(token));
                if !accepted_destroy.get() {
                    answer_destroy(Ok(false));
                }
            });
            let answer_once = answer.clone();
            let req_response = request.clone();
            dialog.connect_response(move |dialog, response| {
                ACTIVE_DIALOGS.with(|reg| reg.borrow_mut().remove(token));
                if !req_response.is_live() || response != gtk::ResponseType::Ok {
                    dialog.close();
                    return answer_once(Ok(false));
                }
                accepted.set(true);
                let Some(printer) = dialog.selected_printer() else {
                    dialog.close();
                    return answer_once(Err("GTK's print dialog chose no printer.".to_owned()));
                };
                let settings = dialog.settings();
                let setup = dialog.page_setup();
                let pdf_setup = sheet_setup.clone();
                let accepts_pdf = printer.accepts_pdf();
                let parent = parent.clone();
                let title = title.clone();
                let path = path.clone();
                let pages = pages.clone();
                let req = req_response.clone();
                dialog.close();
                if !req.is_live() {
                    return answer_once(Ok(false));
                }
                if accepts_pdf {
                    let job = gtk::PrintJob::new(&title, &printer, &settings, &pdf_setup);
                    if let Err(error) = job.set_source_file(&path) {
                        return answer_once(Err(format!(
                            "The PDF could not be given to the printer: {error}"
                        )));
                    }
                    // GTK's callback does not keep the Rust object alive for us; keep one until it answers.
                    let keep = Rc::new(RefCell::new(Some(job.clone())));
                    let release = keep.clone();
                    let answer_job = answer_once.clone();
                    job.send(move |_, result| {
                        release.borrow_mut().take();
                        answer_job(
                            result
                                .map(|_| true)
                                .map_err(|error| format!("The PDF could not be printed: {error}")),
                        );
                    });
                } else {
                    let Some(page_ops) = pages
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .take()
                    else {
                        return answer_once(Err(
                            "The raster print pages were already used.".to_owned()
                        ));
                    };
                    if page_ops.is_empty() {
                        return answer_once(Err("The raster print pages are empty.".to_owned()));
                    }
                    let job_id = NEXT_RASTER_JOB.with(|next| {
                        let mut n = next.borrow_mut();
                        let id = *n;
                        *n = id.wrapping_add(1).max(1);
                        id
                    });
                    let answer_rc: Rc<dyn Fn(Result<bool, String>)> = Rc::new(answer_once.clone());
                    PENDING_RASTER.with(|map| {
                        map.borrow_mut().insert(
                            job_id,
                            PendingRasterPrint {
                                settings,
                                setup,
                                parent,
                                title,
                                answer: answer_rc,
                            },
                        );
                    });
                    std::thread::spawn(move || {
                        let rendered = super::native_raster_argb32_for(&page_ops, &req);
                        glib::MainContext::default().invoke(move || {
                            let Some(pending) =
                                PENDING_RASTER.with(|map| map.borrow_mut().remove(&job_id))
                            else {
                                return;
                            };
                            let result = match rendered {
                                Ok(None) => Ok(false),
                                Err(error) => Err(error),
                                Ok(Some(argb_pages)) => {
                                    if !req.is_live() {
                                        Ok(false)
                                    } else {
                                        argb_pages
                                            .into_iter()
                                            .map(cairo_surface_from_argb32)
                                            .collect::<Result<Vec<_>, _>>()
                                            .and_then(|surfaces| {
                                                print_raster_surfaces(
                                                    surfaces,
                                                    pending.settings,
                                                    pending.setup,
                                                    Some(pending.parent),
                                                    pending.title,
                                                    Some(&req),
                                                )
                                            })
                                    }
                                }
                            };
                            (pending.answer)(result);
                        });
                    });
                }
            });
            dialog.present();
        })
    }
}

/// Linux print-proof seam used by this crate's proof binary; not part of the TSX API.
#[cfg(all(target_os = "linux", any(test, debug_assertions)))]
#[doc(hidden)]
pub fn linux_printers_for_test() -> Result<Vec<String>, String> {
    linux_print::printer_lines()
}

#[cfg(all(target_os = "linux", any(test, debug_assertions)))]
#[doc(hidden)]
pub fn raster_sheet_image_for_test(
    image: bir_sheet::raster::RasterImage,
) -> Result<SheetImage, String> {
    raster_png_image(image)
}

#[cfg(all(target_os = "linux", any(test, debug_assertions)))]
#[doc(hidden)]
pub fn linux_print_raster_to_printer_for_test(
    images: Vec<SheetImage>,
    form: &str,
    printer_name: &str,
) -> Result<(), String> {
    linux_print::print_raster_direct(images, form, printer_name)
}

#[cfg(all(target_os = "linux", any(test, debug_assertions)))]
#[doc(hidden)]
pub fn linux_print_pdf_to_file_for_test(
    path: PathBuf,
    form: &str,
    output_uri: &str,
) -> Result<(), String> {
    linux_print::print_pdf_direct(path, form, None, Some(output_uri.to_owned()))
}

/// Linux CUPS-printer proof seam used by this crate's proof binary; not part of the TSX API.
#[cfg(all(target_os = "linux", any(test, debug_assertions)))]
#[doc(hidden)]
pub fn linux_print_pdf_to_printer_for_test(
    path: PathBuf,
    form: &str,
    printer_name: &str,
) -> Result<(), String> {
    linux_print::print_pdf_direct(path, form, Some(printer_name.to_owned()), None)
}

/// Windows Win32 helpers for print preview dialogs: preview HWND lookup, COM save-as dialog, and process liveness.
#[cfg(all(windows, target_env = "msvc"))]
mod windows_print {
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;
    use std::path::{Path, PathBuf};

    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Shell::{
        Common::COMDLG_FILTERSPEC, FOS_FORCEFILESYSTEM, FileSaveDialog, IFileSaveDialog,
        IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetClassNameW, GetForegroundWindow, GetWindow,
        GetWindowThreadProcessId, InternalGetWindowText, IsWindowVisible,
    };
    use windows::core::{HRESULT, HSTRING, PCWSTR};

    /// One top-level window as the preview-owner search sees it.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(super) struct WindowRecord {
        hwnd: isize,
        pid: u32,
        class: String,
        visible: bool,
        owned: bool,
        title: String,
    }

    #[cfg(test)]
    impl WindowRecord {
        pub(super) fn for_test(
            hwnd: isize,
            pid: u32,
            class: &str,
            visible: bool,
            owned: bool,
            title: &str,
        ) -> Self {
            Self {
                hwnd,
                pid,
                class: class.to_owned(),
                visible,
                owned,
                title: title.to_owned(),
            }
        }
    }

    /// The owner a preview dialog gets: the front window when it is this form's preview, otherwise the one matching
    /// preview of this process. The main window is never a candidate; nor is another app's foreground window.
    pub(super) fn pick_preview_owner(
        foreground: Option<&WindowRecord>,
        all: &[WindowRecord],
        our_pid: u32,
        key: &str,
        main_title: &str,
    ) -> Option<isize> {
        let key = key.to_ascii_lowercase();
        let candidate = |window: &WindowRecord| {
            window.pid == our_pid
                && window.class == "NshWindow"
                && window.visible
                && !window.owned
                && window.title != main_title
                && window.title.to_ascii_lowercase().contains(&key)
        };
        if let Some(front) = foreground.filter(|front| candidate(front)) {
            return Some(front.hwnd);
        }
        let mut candidates = all.iter().filter(|window| candidate(window));
        match (candidates.next(), candidates.next()) {
            (Some(only), None) => Some(only.hwnd),
            _ => None,
        }
    }

    fn window_record(hwnd: HWND, our_pid: u32) -> WindowRecord {
        let mut pid = 0u32;
        let mut class = [0u16; 64];
        // SAFETY: plain queries on a window handle; GetClassNameW writes at most `class.len()` units.
        let (length, visible, owner) = unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            (
                GetClassNameW(hwnd, &mut class),
                IsWindowVisible(hwnd).as_bool(),
                GetWindow(hwnd, GW_OWNER),
            )
        };
        let class = String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)]);
        let title = if pid == our_pid && class == "NshWindow" {
            let mut text = [0u16; 256];
            // SAFETY: it writes at most `text.len()` units into the buffer.
            let length = unsafe { InternalGetWindowText(hwnd, &mut text) };
            String::from_utf16_lossy(&text[..usize::try_from(length).unwrap_or(0)])
        } else {
            String::new()
        };
        WindowRecord {
            hwnd: hwnd.0 as isize,
            pid,
            class,
            visible,
            owned: owner.is_ok_and(|owner| !owner.is_invalid()),
            title,
        }
    }

    unsafe extern "system" fn collect_window(hwnd: HWND, all: LPARAM) -> windows::core::BOOL {
        // SAFETY: `all` is the `&mut (pid, Vec)` passed by `preview_owner` for the duration of EnumWindows.
        let (our_pid, all) = unsafe { &mut *(all.0 as *mut (u32, Vec<WindowRecord>)) };
        all.push(window_record(hwnd, *our_pid));
        windows::core::BOOL(1)
    }

    /// The preview window of `key`, found by class/title rather than whichever surface happened to ask for the panel.
    pub(super) fn preview_owner(key: &str) -> Option<isize> {
        // SAFETY: plain queries.
        let our_pid = unsafe { GetCurrentProcessId() };
        let foreground = unsafe { GetForegroundWindow() };
        let foreground = (!foreground.is_invalid()).then(|| window_record(foreground, our_pid));
        let mut all = (our_pid, Vec::<WindowRecord>::new());
        // SAFETY: the callback only reads each window and pushes into `all`, which outlives the call.
        let _ = unsafe {
            EnumWindows(
                Some(collect_window),
                LPARAM(&mut all as *mut (u32, Vec<WindowRecord>) as isize),
            )
        };
        pick_preview_owner(
            foreground.as_ref(),
            &all.1,
            our_pid,
            key,
            crate::os_login::APP_WINDOW_TITLE,
        )
    }

    /// The owner a Windows preview dialog gets: the matched preview window when title lookup finds one,
    /// or the presenting window when the key does not appear in a privacy-safe title (e.g. `draft-<id>`).
    pub(super) fn choose_dialog_owner(
        key: &str,
        preview: Option<isize>,
        presenting: Option<isize>,
    ) -> Option<isize> {
        let owner = preview.or(presenting);
        if owner.is_none() {
            tracing::warn!(%key, "print preview dialog: no owner window");
        }
        owner
    }

    /// The shell item of a folder path, for the dialog's first folder.
    fn shell_item(path: &Path) -> windows::core::Result<IShellItem> {
        // SAFETY: a valid wide string whose lifetime covers the call.
        unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None) }
    }

    /// The display path of `item`.
    fn item_path(item: &IShellItem) -> windows::core::Result<Option<PathBuf>> {
        // SAFETY: the shell-owned name is copied, then freed.
        unsafe {
            let name = item.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = Some(PathBuf::from(OsString::from_wide(name.as_wide())));
            CoTaskMemFree(Some(name.0 as *const _));
            Ok(path)
        }
    }

    /// Save-as dialog `dialog`, owned by the preview window handle `foreground` when there is one. It is the print
    /// preview's own panel rather than the main window surface's, so Windows does not lift the main window over the
    /// preview when it opens or closes.
    pub(super) fn save_path_owned(
        request: super::SaveDialog,
        foreground: isize,
    ) -> Result<Option<PathBuf>, String> {
        let work = move || {
            // SAFETY: this thread becomes a single-threaded COM apartment, balanced before it ends.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }
                .map_err(|error| format!("The save panel could not open: {error}"))?;
            let answer = (|| {
                let owned = foreground;
                let owner = (owned != 0).then_some(HWND(owned as *mut c_void));
                unsafe {
                    let dialog: IFileSaveDialog =
                        CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
                    dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM)?;
                    if let Some(name) = &request.file_name {
                        dialog.SetFileName(&HSTRING::from(name.as_str()))?;
                    }
                    if let Some(title) = &request.title {
                        dialog.SetTitle(&HSTRING::from(title.as_str()))?;
                    }
                    if let Some(label) = &request.button_label {
                        dialog.SetOkButtonLabel(&HSTRING::from(label.as_str()))?;
                    }
                    if let Some(folder) =
                        request.directory.as_ref().and_then(|d| shell_item(d).ok())
                    {
                        dialog.SetFolder(&folder)?;
                    }
                    if !request.filters.is_empty() {
                        let strings: Vec<(HSTRING, HSTRING)> = request
                            .filters
                            .iter()
                            .map(|filter| {
                                let pattern = filter
                                    .extensions
                                    .iter()
                                    .map(|extension| format!("*.{extension}"))
                                    .collect::<Vec<_>>()
                                    .join(";");
                                (
                                    HSTRING::from(format!("{} ({pattern})", filter.name)),
                                    HSTRING::from(pattern),
                                )
                            })
                            .collect();
                        let specs: Vec<COMDLG_FILTERSPEC> = strings
                            .iter()
                            .map(|(name, pattern)| COMDLG_FILTERSPEC {
                                pszName: PCWSTR(name.as_ptr()),
                                pszSpec: PCWSTR(pattern.as_ptr()),
                            })
                            .collect();
                        dialog.SetFileTypes(&specs)?;
                        if let Some(extension) = request.filters[0].extensions.first() {
                            dialog.SetDefaultExtension(&HSTRING::from(extension.as_str()))?;
                        }
                    }
                    match dialog.Show(owner) {
                        Ok(()) => item_path(&dialog.GetResult()?),
                        Err(error)
                            if error.code()
                                == HRESULT::from_win32(
                                    windows::Win32::Foundation::ERROR_CANCELLED.0,
                                ) =>
                        {
                            Ok(None)
                        }
                        Err(error) => Err(error),
                    }
                }
            })();
            // SAFETY: balances the successful CoInitializeEx above on this thread.
            unsafe { CoUninitialize() };
            answer.map_err(|error| format!("The save panel could not open: {error}"))
        };
        std::thread::Builder::new()
            .name("print-save-dialog".into())
            .spawn(work)
            .map_err(|error| format!("The save panel could not open: {error}"))?
            .join()
            .unwrap_or_else(|_| Err("The save panel ended without an answer.".to_owned()))
    }

    /// Whether the process `pid` is running.
    pub(super) fn process_alive(pid: u32) -> bool {
        use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
        use windows::Win32::System::Threading::{
            GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        // SAFETY: opening a process to ask for its exit code, and closing the handle.
        unsafe {
            let process = match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(process) => process,
                // Gone, or not ours to ask: one we may not open (another account's) counts as running.
                Err(error) => return error.code() == windows::Win32::Foundation::E_ACCESSDENIED,
            };
            let mut code = 0u32;
            let running =
                GetExitCodeProcess(process, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
            let _ = CloseHandle(process);
            running
        }
    }
}

/// The iOS print sheet: UIKit's UIPrintInteractionController with the final native PDF file as its printing item,
/// so the system shows its own page previews, printer choice, copies and share action. One sheet at a time
/// ([`native_sheet::NativeSheet`]); the sheet asks the printer for A4. UIKit is linked by the NSH host; its classes
/// are looked up at run time.
#[cfg(target_os = "ios")]
mod ios_print {
    use std::cell::{Cell, OnceCell};
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::time::Instant;

    use block2::RcBlock;
    use dispatch2::{DispatchQueue, DispatchTime};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol};
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSString, NSURL};

    use super::native_sheet::{self, Presentation};

    /// `UIPrintInfoOutputGeneral`: text and graphics.
    const OUTPUT_GENERAL: isize = 0;

    define_class!(
        /// The print sheet's delegate: asks the printer for the return's A4 paper.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "BuwizPrintPaperDelegate"]
        struct PaperDelegate;

        unsafe impl NSObjectProtocol for PaperDelegate {}

        impl PaperDelegate {
            /// `UIPrintInteractionControllerDelegate`: the printer's paper that best fits A4.
            #[unsafe(method_id(printInteractionController:choosePaper:))]
            fn choose_paper(
                &self,
                _controller: &AnyObject,
                papers: &AnyObject,
            ) -> Option<Retained<AnyObject>> {
                best_a4(papers)
            }
        }
    );

    /// The printer paper in `papers` that best fits the return's A4 sheet.
    fn best_a4(papers: &AnyObject) -> Option<Retained<AnyObject>> {
        let (width, height) = native_sheet::paper_size_pt();
        let class = AnyClass::get(c"UIPrintPaper")?;
        // SAFETY: UIKit's documented class method, on the main thread (delegate calls come there).
        unsafe {
            msg_send![
                class,
                bestPaperForPageSize: CGSize::new(width, height),
                withPapersFromArray: papers
            ]
        }
    }

    impl PaperDelegate {
        fn new(mtm: MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(());
            // SAFETY: NSObject's designated initializer.
            unsafe { msg_send![super(this), init] }
        }
    }

    thread_local! {
        /// UIKit holds the delegate weakly; the one (stateless) delegate lives here on the main thread.
        static PAPER: OnceCell<Retained<PaperDelegate>> = const { OnceCell::new() };
        /// When a sheet last came down: the next one waits out [`native_sheet::SETTLE`] from then.
        static LAST_TAKE_DOWN: Cell<Option<Instant>> = const { Cell::new(None) };
        /// A sheet UIKit accepted is up (until it closes or is taken down).
        static UP: Cell<bool> = const { Cell::new(false) };
    }

    /// A sheet that was up came down now: the next one waits out the settle time from here.
    fn came_down() {
        if UP.with(|up| up.replace(false)) {
            LAST_TAKE_DOWN.with(|last| last.set(Some(Instant::now())));
        }
    }

    /// What became of one presentation.
    enum Presented {
        /// UIKit put the sheet up (or it was answered meanwhile and was taken straight down).
        Up,
        /// UIKit refused to present it.
        Refused,
    }

    /// Presents the print sheet for the PDF at `path` on the main thread; answers once it closes: true when the job
    /// was sent, false when the person cancelled or the app took the sheet down (a lock, sign-out, leaving the
    /// return, a newer sheet).
    pub(super) fn present(
        path: PathBuf,
        title: String,
        request: super::PreviewRequest,
    ) -> Result<bool, String> {
        let (ticket, answer) = super::native_sheet().begin(&request.id);
        DispatchQueue::main().exec_async(move || schedule(ticket, path, title, request, 0));
        answer
            .recv()
            .map_err(|_| "The print sheet closed without a result.".to_owned())?
    }

    /// Presents the sheet of `ticket` once UIKit has settled from the last sheet that came down, if nothing answered
    /// it meanwhile. A refused presentation is tried again after the settle time, up to
    /// [`native_sheet::PRESENT_ATTEMPTS`] tries in all. Main thread only.
    fn schedule(
        ticket: u64,
        path: PathBuf,
        title: String,
        request: super::PreviewRequest,
        attempt: u32,
    ) {
        if !super::native_sheet().is_current(ticket) {
            return;
        }
        let wait =
            LAST_TAKE_DOWN.with(|last| native_sheet::settle_delay(last.get(), Instant::now()));
        if let Some(wait) = wait {
            let when = DispatchTime::try_from(wait).unwrap_or(DispatchTime::NOW);
            let later = move || schedule(ticket, path, title, request, attempt);
            if DispatchQueue::main().after(when, later).is_ok() {
                return;
            }
            super::native_sheet().finish(
                Some(ticket),
                Err("The print sheet could not open.".to_owned()),
            );
            return;
        }
        // SAFETY: runs on the main thread (every caller is a main-queue block).
        match unsafe { show(ticket, &path, &title, &request) } {
            Ok(Presented::Up) => {}
            Ok(Presented::Refused) if attempt + 1 < native_sheet::PRESENT_ATTEMPTS => {
                LAST_TAKE_DOWN.with(|last| last.set(Some(Instant::now())));
                schedule(ticket, path, title, request, attempt + 1);
            }
            Ok(Presented::Refused) => {
                super::native_sheet().finish(
                    Some(ticket),
                    Err("The print sheet could not open.".to_owned()),
                );
            }
            Err(error) => {
                super::native_sheet().finish(Some(ticket), Err(error));
            }
        }
    }

    /// The shared print controller.
    ///
    /// # Safety
    /// Main thread only.
    unsafe fn controller() -> Option<Retained<AnyObject>> {
        let class = AnyClass::get(c"UIPrintInteractionController")?;
        // SAFETY: UIKit's documented class method, on the main thread (the caller's contract).
        unsafe { msg_send![class, sharedPrintController] }
    }

    /// Takes the sheet down at once (no animation, so a next sheet is never refused while this one slides away)
    /// and lets go of the PDF.
    ///
    /// # Safety
    /// Main thread only.
    unsafe fn take_down(controller: &AnyObject) {
        let none: Option<&AnyObject> = None;
        // SAFETY: UIKit's documented API, on the main thread (the caller's contract); dismissing a controller that
        // shows nothing does nothing.
        unsafe {
            came_down();
            let _: () = msg_send![controller, dismissAnimated: false];
            let _: () = msg_send![controller, setPrintingItem: none];
        }
    }

    /// Shows the sheet of `ticket`. Its answer comes from UIKit's completion, [`dismiss`] or a newer sheet,
    /// whichever is first.
    ///
    /// # Safety
    /// Main thread only.
    unsafe fn show(
        ticket: u64,
        path: &std::path::Path,
        title: &str,
        request: &super::PreviewRequest,
    ) -> Result<Presented, String> {
        let mtm = MainThreadMarker::new().ok_or("The print sheet must open on the main thread.")?;
        request.check()?;
        let class =
            AnyClass::get(c"UIPrintInteractionController").ok_or("UIKit printing is missing.")?;
        // SAFETY: UIKit's documented API, on the main thread (the caller's contract). The completion block runs on
        // the main thread once, when the sheet closes.
        unsafe {
            let available: Bool = msg_send![class, isPrintingAvailable];
            if !available.as_bool() {
                return Err("Printing is not available on this device.".to_owned());
            }
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            let printable: Bool = msg_send![class, canPrintURL: &*url];
            if !printable.as_bool() {
                return Err("The print sheet cannot read the PDF.".to_owned());
            }
            let controller = controller().ok_or("UIKit gave no print controller.")?;
            // A sheet still up, or still sliding away, belongs to a request that already has its answer.
            take_down(&controller);
            let info_class = AnyClass::get(c"UIPrintInfo").ok_or("UIPrintInfo is missing.")?;
            let info: Retained<AnyObject> = msg_send![info_class, printInfo];
            let _: () = msg_send![&info, setOutputType: OUTPUT_GENERAL];
            let name = NSString::from_str(title);
            let _: () = msg_send![&info, setJobName: &*name];
            let _: () = msg_send![&controller, setPrintInfo: &*info];
            PAPER.with(|paper| {
                let delegate = paper.get_or_init(|| PaperDelegate::new(mtm));
                let _: () = msg_send![&controller, setDelegate: &**delegate];
            });
            // The file itself: UIKit reads it, so the PDF is not copied into memory again.
            let _: () = msg_send![&controller, setPrintingItem: &*url];
            let closed = controller.clone();
            // UIKit calls the completion of a presentation it refused too: that is no answer from the person.
            let refused = Rc::new(Cell::new(false));
            let refused_here = Rc::clone(&refused);
            let done = RcBlock::new(
                move |_: *mut AnyObject, completed: Bool, error: *mut AnyObject| {
                    if refused_here.get() {
                        return;
                    }
                    let error = error.as_ref().map(|error| {
                        let text: Option<Retained<NSString>> =
                            msg_send![error, localizedDescription];
                        text.map(|text| text.to_string()).unwrap_or_default()
                    });
                    tracing::info!(
                        completed = completed.as_bool(),
                        ?error,
                        "print preview: the iOS print sheet closed"
                    );
                    let answer = native_sheet::completion_answer(completed.as_bool(), error);
                    // A late completion of a sheet already answered must not touch the sheet now up.
                    if super::native_sheet().finish(Some(ticket), answer) {
                        came_down();
                        let none: Option<&AnyObject> = None;
                        let _: () = msg_send![&closed, setPrintingItem: none];
                    }
                },
            );
            request.check().inspect_err(|_| take_down(&controller))?;
            let idiom: isize = AnyClass::get(c"UIDevice")
                .and_then(|device| {
                    let current: Option<Retained<AnyObject>> = msg_send![device, currentDevice];
                    current
                })
                .map_or(0, |current| msg_send![&current, userInterfaceIdiom]);
            let shown: Bool = match native_sheet::presentation_for(idiom) {
                Presentation::Sheet => {
                    msg_send![&controller, presentAnimated: true, completionHandler: &*done]
                }
                Presentation::Popover => {
                    let Some(view) = crate::export_ios::top_view_controller().and_then(|top| {
                        let view: Option<Retained<AnyObject>> = msg_send![&top, view];
                        view
                    }) else {
                        take_down(&controller);
                        return Err("There is no window to show the print sheet in.".to_owned());
                    };
                    let bounds: CGRect = msg_send![&view, bounds];
                    let anchor = CGRect::new(
                        CGPoint::new(bounds.size.width / 2.0, bounds.size.height / 2.0),
                        CGSize::new(1.0, 1.0),
                    );
                    msg_send![
                        &controller,
                        presentFromRect: anchor,
                        inView: &*view,
                        animated: true,
                        completionHandler: &*done
                    ]
                }
            };
            if !shown.as_bool() {
                refused.set(true);
                take_down(&controller);
                return Ok(Presented::Refused);
            }
            UP.with(|up| up.set(true));
            let owned = super::native_sheet().shown(ticket);
            if !owned {
                // Answered while it came up (a lock, a newer sheet): nobody waits for this sheet.
                take_down(&controller);
            }
        }
        Ok(Presented::Up)
    }

    /// Takes down the sheet, if one is up, and answers its waiter at once (false): a lock or sign-out never waits
    /// for UIKit's animation or completion, which may not come for a programmatic dismiss.
    pub(super) fn dismiss() {
        super::native_sheet().finish(None, Ok(false));
        DispatchQueue::main().exec_async(|| {
            // SAFETY: on the main thread.
            unsafe {
                if let Some(controller) = controller() {
                    take_down(&controller);
                }
            }
        });
    }
}

/// The macOS print implementation through objc2, on the main thread (every AppKit call is posted to the main
/// queue and waited for; callers are worker threads, never the main thread and never the engine's). macOS uses
/// PDFKit and the native PDF bytes; iOS has its own native handoff in `ios_print`. The hidden WKWebView capture
/// (`make_pdf`) is compiled only for the print oracle (`print-oracle`), which records today's web-view print.
/// Pure macOS native print policy logic (paper/orientation classification, double-present guard,
/// completion-delegate outcome mapping, and per-request panel tracking), unit-tested on all platforms.
#[cfg(any(target_os = "macos", test))]
mod mac_print_policy {
    use std::collections::HashMap;

    use super::{PAPER_HEIGHT_PT, PAPER_WIDTH_PT};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum MacPaperOrientation {
        Portrait,
        Landscape,
    }

    impl MacPaperOrientation {
        #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
        pub(super) fn ns_value(self) -> isize {
            match self {
                Self::Portrait => 0,
                Self::Landscape => 1,
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub(super) struct MacPaperSpec {
        pub(super) paper_name: Option<&'static str>,
        pub(super) width_pt: f64,
        pub(super) height_pt: f64,
        pub(super) orientation: MacPaperOrientation,
    }

    /// Classifies a sheet page size for `NSPrintInfo`: portrait and landscape A4 both carry
    /// `paperName = "iso-a4"` so CUPS PPDs select the A4 tray; landscape pages set
    /// `NSPaperOrientationLandscape`.
    pub(super) fn classify_mac_paper(width_pt: f64, height_pt: f64) -> MacPaperSpec {
        let a4_w = f64::from(PAPER_WIDTH_PT);
        let a4_h = f64::from(PAPER_HEIGHT_PT);
        if (width_pt - a4_w).abs() <= 1.0 && (height_pt - a4_h).abs() <= 1.0 {
            MacPaperSpec {
                paper_name: Some("iso-a4"),
                width_pt: a4_w,
                height_pt: a4_h,
                orientation: MacPaperOrientation::Portrait,
            }
        } else if (width_pt - a4_h).abs() <= 1.0 && (height_pt - a4_w).abs() <= 1.0 {
            MacPaperSpec {
                paper_name: Some("iso-a4"),
                width_pt: a4_h,
                height_pt: a4_w,
                orientation: MacPaperOrientation::Landscape,
            }
        } else {
            let orientation = if width_pt > height_pt {
                MacPaperOrientation::Landscape
            } else {
                MacPaperOrientation::Portrait
            };
            MacPaperSpec {
                paper_name: None,
                width_pt,
                height_pt,
                orientation,
            }
        }
    }

    /// Decides whether `mac::print_pdf` may present a print sheet on the preview window.
    /// A revoked preview returns an error; a window that already has an attached sheet is a
    /// safe no-op (`Ok(false)`) so double-clicks never collide two modal sheets.
    pub(super) fn can_present_sheet(
        has_attached_sheet: bool,
        request_live: bool,
    ) -> Result<bool, String> {
        if !request_live {
            return Err("The preview is closed or was replaced.".to_owned());
        }
        if has_attached_sheet {
            return Ok(false);
        }
        Ok(true)
    }

    /// Maps `printOperationDidRun:success:contextInfo:` into `Print::print`'s `Result<bool, String>`.
    pub(super) fn print_did_run_result(success: bool, request_live: bool) -> Result<bool, String> {
        Ok(success && request_live)
    }

    pub(super) struct MacPanelRegistry<T> {
        next_token: u64,
        entries: HashMap<u64, (String, T)>,
    }

    impl<T> Default for MacPanelRegistry<T> {
        fn default() -> Self {
            Self {
                next_token: 1,
                entries: HashMap::new(),
            }
        }
    }

    impl<T> MacPanelRegistry<T> {
        pub(super) fn register(&mut self, request_id: String, panel: T) -> u64 {
            let token = self.next_token;
            self.next_token = self.next_token.wrapping_add(1).max(1);
            self.entries.insert(token, (request_id, panel));
            token
        }

        pub(super) fn remove(&mut self, token: u64) -> Option<T> {
            self.entries.remove(&token).map(|(_, panel)| panel)
        }

        pub(super) fn take_for_request(&mut self, request_id: &str) -> Vec<T> {
            let tokens: Vec<u64> = self
                .entries
                .iter()
                .filter_map(|(&token, (id, _))| (id == request_id).then_some(token))
                .collect();
            tokens
                .into_iter()
                .filter_map(|token| self.entries.remove(&token).map(|(_, panel)| panel))
                .collect()
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    #[cfg(feature = "print-oracle")]
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    use std::time::Duration;
    #[cfg(feature = "print-oracle")]
    use std::time::Instant;

    use block2::RcBlock;
    use dispatch2::DispatchQueue;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_foundation::{NSArray, NSObject, NSPoint, NSRect, NSSize, NSString, NSURL};

    use super::mac_print_policy::{
        MacPanelRegistry, can_present_sheet, classify_mac_paper, print_did_run_result,
    };
    #[cfg(feature = "print-oracle")]
    use super::{CSS_PER_PT, assemble_pdf, capture_rect_size, for_capture};
    use super::{PAPER_HEIGHT_PT, PAPER_WIDTH_PT};
    #[cfg(feature = "print-oracle")]
    use objc2_foundation::NSData;

    /// Twice the measured WK-real-path correction, in media-box origin points. PDFKit's recentered
    /// midpoint cancels half of an origin move, so these produce the oracle's +0.265/+0.195 pt correction.
    pub(super) const WK_ORACLE_MEDIA_BOX_X_PT: f64 = -0.53;
    pub(super) const WK_ORACLE_MEDIA_BOX_Y_PT: f64 = 0.39;

    static ACTIVE_PANEL_COUNT: AtomicUsize = AtomicUsize::new(0);

    enum ActiveMacPanel {
        PrintSheet(Retained<AnyObject>),
        SavePanel(Retained<AnyObject>),
    }

    impl ActiveMacPanel {
        fn dismiss(self) {
            // SAFETY: AppKit's documented sheet/save-panel cancel APIs, on the main thread.
            unsafe {
                match self {
                    Self::PrintSheet(window) => {
                        let sheet: Option<Retained<AnyObject>> = msg_send![&window, attachedSheet];
                        if let Some(sheet) = sheet {
                            // NSModalResponseCancel = 0.
                            let _: () = msg_send![&window, endSheet: &*sheet, returnCode: 0isize];
                        }
                    }
                    Self::SavePanel(panel) => {
                        let _: () = msg_send![&panel, cancel: std::ptr::null::<AnyObject>()];
                    }
                }
            }
        }
    }

    struct PrintDelegateIvars {
        tx: RefCell<Option<mpsc::Sender<Result<bool, String>>>>,
        request: super::PreviewRequest,
        token: Cell<u64>,
        handoff_dir: RefCell<Option<super::PrintJobDir>>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = PrintDelegateIvars]
        #[name = "EbirPrintOperationDelegate"]
        struct PrintOperationDelegate;

        impl PrintOperationDelegate {
            #[unsafe(method(printOperationDidRun:success:contextInfo:))]
            fn print_operation_did_run(
                &self,
                _operation: *const AnyObject,
                success: Bool,
                _context_info: *mut std::ffi::c_void,
            ) {
                let ivars = self.ivars();
                let token = ivars.token.get();
                if token != 0 {
                    unregister_panel(token);
                }
                let result = print_did_run_result(success.as_bool(), ivars.request.is_live());
                if let Some(tx) = ivars.tx.borrow_mut().take() {
                    let _ = tx.send(result);
                }
                let _ = ivars.handoff_dir.borrow_mut().take();
                let _keep_until_return = if token != 0 {
                    ACTIVE_DELEGATES.with(|map| map.borrow_mut().remove(&token))
                } else {
                    None
                };
            }
        }
    );

    thread_local! {
        static ACTIVE_PANELS: RefCell<MacPanelRegistry<ActiveMacPanel>> =
            RefCell::new(MacPanelRegistry::default());
        static ACTIVE_DELEGATES: RefCell<HashMap<u64, Retained<PrintOperationDelegate>>> =
            RefCell::new(HashMap::new());
    }

    fn register_panel(request_id: String, panel: ActiveMacPanel) -> u64 {
        ACTIVE_PANEL_COUNT.fetch_add(1, Ordering::SeqCst);
        ACTIVE_PANELS.with(|reg| reg.borrow_mut().register(request_id, panel))
    }

    fn unregister_panel(token: u64) {
        let removed = ACTIVE_PANELS.with(|reg| reg.borrow_mut().remove(token).is_some());
        if removed {
            ACTIVE_PANEL_COUNT.fetch_sub(1, Ordering::SeqCst);
        }
    }

    fn dismiss_panels_now(request_id: &str) {
        let panels = ACTIVE_PANELS.with(|reg| reg.borrow_mut().take_for_request(request_id));
        if !panels.is_empty() {
            ACTIVE_PANEL_COUNT.fetch_sub(panels.len(), Ordering::SeqCst);
        }
        for panel in panels {
            panel.dismiss();
        }
    }

    /// Dismisses any attached `NSPrintOperation` sheet or open `NSSavePanel` belonging to
    /// `request_id` on the AppKit main thread before the preview's temporary folder is removed.
    pub(super) fn dismiss_for_request(request_id: &str) {
        if ACTIVE_PANEL_COUNT.load(Ordering::SeqCst) == 0 {
            return;
        }
        if MainThreadMarker::new().is_some() {
            dismiss_panels_now(request_id);
            return;
        }
        let id = request_id.to_owned();
        let (tx, rx) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            dismiss_panels_now(&id);
            let _ = tx.send(());
        });
        let _ = rx.recv_timeout(Duration::from_secs(2));
    }

    #[cfg(feature = "print-oracle")]
    #[link(name = "WebKit", kind = "framework")]
    unsafe extern "C" {}
    #[link(name = "PDFKit", kind = "framework")]
    unsafe extern "C" {}

    #[cfg(feature = "print-oracle")]
    thread_local! {
        /// The hidden web view of the capture running on the main thread.
        static WEB: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    }

    /// One capture at a time (the hidden web view is shared).
    #[cfg(feature = "print-oracle")]
    static CAPTURE: Mutex<()> = Mutex::new(());

    /// The PDF of `html`: a hidden WKWebView loads it, `createPDF` captures each A4 sheet as one page, bir-print
    /// normalizes the pages from CSS pixels to points and merges them.
    #[cfg(feature = "print-oracle")]
    pub(super) fn make_pdf(html: &str) -> Result<Vec<u8>, String> {
        let _one = CAPTURE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let pages = capture(for_capture(html));
        DispatchQueue::main()
            .exec_sync(|| WEB.with(|web| web.borrow_mut().take()).map_or((), drop));
        assemble_pdf(&pages?, html)
    }

    /// Loads `html` in a hidden web view and captures each sheet.
    #[cfg(feature = "print-oracle")]
    fn capture(html: String) -> Result<Vec<Vec<u8>>, String> {
        let width = f64::from(PAPER_WIDTH_PT) * CSS_PER_PT;
        let height = f64::from(PAPER_HEIGHT_PT) * CSS_PER_PT;
        let (tx, rx) = mpsc::channel::<bool>();
        DispatchQueue::main().exec_sync(move || {
            // SAFETY: WebKit's documented API, on the main thread.
            let made = unsafe {
                let Some(class) = AnyClass::get(c"WKWebView") else {
                    let _ = tx.send(false);
                    return;
                };
                let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height));
                let Some(configuration_class) = AnyClass::get(c"WKWebViewConfiguration") else {
                    let _ = tx.send(false);
                    return;
                };
                let configuration_alloc: objc2::rc::Allocated<AnyObject> =
                    msg_send![configuration_class, alloc];
                let configuration: Option<Retained<AnyObject>> =
                    msg_send![configuration_alloc, init];
                let Some(configuration) = configuration else {
                    let _ = tx.send(false);
                    return;
                };
                let alloc: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
                let web: Option<Retained<AnyObject>> =
                    msg_send![alloc, initWithFrame: frame, configuration: &*configuration];
                let Some(web) = web else {
                    let _ = tx.send(false);
                    return;
                };
                let page = NSString::from_str(&html);
                let _: Option<Retained<AnyObject>> =
                    msg_send![&web, loadHTMLString: &*page, baseURL: Option::<&NSURL>::None];
                WEB.with(|cell| *cell.borrow_mut() = Some(web));
                true
            };
            let _ = tx.send(made);
        });
        if !rx.recv().unwrap_or(false) {
            return Err("WebKit is not available.".to_owned());
        }
        // Loaded: not loading and the progress at its end.
        let started = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(60));
            let (tx, rx) = mpsc::channel();
            DispatchQueue::main().exec_sync(move || {
                let ready = WEB.with(|cell| {
                    cell.borrow().as_ref().map(|web| {
                        // SAFETY: WebKit's documented API, on the main thread.
                        unsafe {
                            let loading: Bool = msg_send![&**web, isLoading];
                            let progress: f64 = msg_send![&**web, estimatedProgress];
                            !loading.as_bool() && progress >= 1.0
                        }
                    })
                });
                let _ = tx.send(ready);
            });
            match rx.recv().ok().flatten() {
                None => return Err("The sheet's web view went away.".to_owned()),
                Some(true) => break,
                Some(false) if started.elapsed() > Duration::from_secs(20) => {
                    return Err("The sheet took too long to load.".to_owned());
                }
                Some(false) => {}
            }
        }
        let count = eval_number("document.querySelectorAll('.sheet').length")?.max(1.0) as usize;
        let (capture_width, capture_height) = capture_rect_size();
        let mut pages = Vec::with_capacity(count);
        for index in 0..count {
            let (tx, rx) = mpsc::channel::<Result<Vec<u8>, String>>();
            DispatchQueue::main().exec_sync(move || {
                WEB.with(|cell| {
                    let Some(web) = cell.borrow().clone() else {
                        let _ = tx.send(Err("The sheet's web view went away.".to_owned()));
                        return;
                    };
                    // SAFETY: WebKit's documented API, on the main thread; the block runs on the main thread
                    // once, with the page's data or an error.
                    unsafe {
                        let Some(class) = AnyClass::get(c"WKPDFConfiguration") else {
                            let _ = tx.send(Err("WKPDFConfiguration is missing (macOS 11 or later).".to_owned()));
                            return;
                        };
                        let config: Retained<AnyObject> = msg_send![class, new];
                        let rect = NSRect::new(
                            NSPoint::new(0.0, height * index as f64),
                            NSSize::new(capture_width, capture_height),
                        );
                        let _: () = msg_send![&config, setRect: rect];
                        let done = RcBlock::new(move |data: *mut NSData, error: *mut AnyObject| {
                            let answer = match data.as_ref() {
                                Some(data) => Ok(data.to_vec()),
                                None if !error.is_null() => {
                                    let text: Option<Retained<NSString>> = msg_send![&*error, localizedDescription];
                                    Err(text.map(|t| t.to_string()).unwrap_or_else(|| "createPDF failed".to_owned()))
                                }
                                None => Err("createPDF gave nothing".to_owned()),
                            };
                            let _ = tx.send(answer);
                        });
                        let _: () = msg_send![&*web, createPDFWithConfiguration: &*config, completionHandler: &*done];
                    }
                });
            });
            match rx.recv_timeout(Duration::from_secs(20)) {
                Ok(Ok(bytes)) => pages.push(bytes),
                Ok(Err(why)) => return Err(format!("Page {}: {why}", index + 1)),
                Err(_) => return Err(format!("Page {} timed out.", index + 1)),
            }
        }
        Ok(pages)
    }

    /// Evaluates `script` in the hidden web view: its number.
    #[cfg(feature = "print-oracle")]
    fn eval_number(script: &'static str) -> Result<f64, String> {
        let (tx, rx) = mpsc::channel::<Option<f64>>();
        DispatchQueue::main().exec_sync(move || {
            WEB.with(|cell| {
                let Some(web) = cell.borrow().clone() else {
                    let _ = tx.send(None);
                    return;
                };
                // SAFETY: WebKit's documented API on the main thread; a number result is an NSNumber.
                unsafe {
                    let js = NSString::from_str(script);
                    let done =
                        RcBlock::new(move |result: *mut AnyObject, _error: *mut AnyObject| {
                            let number = result.as_ref().map(|r| {
                                let value: f64 = msg_send![r, doubleValue];
                                value
                            });
                            let _ = tx.send(number);
                        });
                    let _: () =
                        msg_send![&*web, evaluateJavaScript: &*js, completionHandler: &*done];
                }
            });
        });
        rx.recv_timeout(Duration::from_secs(10))
            .ok()
            .flatten()
            .ok_or_else(|| "The sheet did not answer.".to_owned())
    }

    /// The print operation for the PDF at `path`: PDFKit's, A4 (595.28 x 841.89 pt), no margins, no scaling, with the
    /// print panel. Main-thread work (AppKit objects), so it is built and run in the one block of `print_pdf`.
    fn print_operation_for(
        path: &str,
        job_name: &str,
        save_output: Option<&Path>,
        media_box_shift: (f64, f64),
    ) -> Result<Retained<AnyObject>, String> {
        // SAFETY: AppKit's and PDFKit's documented API.
        unsafe {
            let document_class = AnyClass::get(c"PDFDocument").ok_or("PDFKit is missing.")?;
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let alloc: objc2::rc::Allocated<AnyObject> = msg_send![document_class, alloc];
            let document: Option<Retained<AnyObject>> = msg_send![alloc, initWithURL: &*url];
            let document = document.ok_or("The PDF did not open.")?;
            // PDFKit centers the media box's midpoint in the printer's imageable area while drawing
            // keeps the page coordinate origin. Moving the media-box origin by twice the measured
            // WK-real-path correction moves the printed result by that correction (half of the move
            // is canceled by the recentered midpoint). Quartz rounds the output A4 height to 842 pt;
            // these are the exact corrections measured against the WK oracle.
            let pages: usize = msg_send![&document, pageCount];
            let mut first_size = (f64::from(PAPER_WIDTH_PT), f64::from(PAPER_HEIGHT_PT));
            for index in 0..pages {
                let page: Retained<AnyObject> = msg_send![&document, pageAtIndex: index];
                let bounds: NSRect = msg_send![&page, boundsForBox: 0isize];
                if index == 0 && bounds.size.width > 0.0 && bounds.size.height > 0.0 {
                    first_size = (bounds.size.width, bounds.size.height);
                }
                let adjusted = NSRect::new(
                    NSPoint::new(
                        bounds.origin.x + media_box_shift.0,
                        bounds.origin.y + media_box_shift.1,
                    ),
                    bounds.size,
                );
                let _: () = msg_send![&page, setBounds: adjusted, forBox: 0isize];
            }
            let info_class = AnyClass::get(c"NSPrintInfo").ok_or("AppKit has no NSPrintInfo.")?;
            let info: Retained<AnyObject> = msg_send![info_class, new];
            let spec = classify_mac_paper(first_size.0, first_size.1);
            let paper = NSSize::new(spec.width_pt, spec.height_pt);
            let _: () = msg_send![&info, setPaperSize: paper];
            if let Some(name) = spec.paper_name {
                let paper_name = NSString::from_str(name);
                let _: () = msg_send![&info, setPaperName: &*paper_name];
            }
            let _: () = msg_send![&info, setOrientation: spec.orientation.ns_value()];
            let _: () = msg_send![&info, setTopMargin: 0.0f64];
            let _: () = msg_send![&info, setBottomMargin: 0.0f64];
            let _: () = msg_send![&info, setLeftMargin: 0.0f64];
            let _: () = msg_send![&info, setRightMargin: 0.0f64];
            if let Some(output) = save_output {
                let disposition = NSString::from_str("NSPrintSaveJob");
                let _: () = msg_send![&info, setJobDisposition: &*disposition];
                let output_string = NSString::from_str(&output.display().to_string());
                let url = NSURL::fileURLWithPath(&output_string);
                let dictionary: Retained<AnyObject> = msg_send![&info, dictionary];
                let key = NSString::from_str("NSJobSavingURL");
                let _: () = msg_send![&dictionary, setObject: &*url, forKey: &*key];
            }
            // Today's print centers the sheet in the printer's imageable area. PDFKit moves every glyph and rule
            // uniformly there without scaling them; pinning the default keeps that behavior explicit.
            let _: () = msg_send![&info, setHorizontallyCentered: Bool::YES];
            let _: () = msg_send![&info, setVerticallyCentered: Bool::YES];
            // kPDFPrintPageScaleNone = 0.
            let operation: Option<Retained<AnyObject>> = msg_send![
                &document,
                printOperationForPrintInfo: &*info,
                scalingMode: 0isize,
                autoRotate: Bool::NO
            ];
            let operation = operation.ok_or("PDFKit gave no print operation.")?;
            let job_name = NSString::from_str(job_name);
            let _: () = msg_send![&operation, setJobTitle: &*job_name];
            let _: () = msg_send![&operation, setShowsPrintPanel: Bool::YES];
            Ok(operation)
        }
    }

    pub(super) fn print_operation(
        path: &str,
        job_name: &str,
    ) -> Result<Retained<AnyObject>, String> {
        print_operation_for(
            path,
            job_name,
            None,
            (WK_ORACLE_MEDIA_BOX_X_PT, WK_ORACLE_MEDIA_BOX_Y_PT),
        )
    }

    /// Print `path` to a PDF at `output` without a panel or printer. Tests and the macOS native
    /// print gate use AppKit's save-job disposition so the measured output is the same PDFKit
    /// print operation the Print button uses.
    #[cfg(any(test, debug_assertions))]
    /// Prints `path` to the PDF `output` through the same PDFKit operation Print uses, with the page's media box
    /// moved by `media_box_shift` (Print passes the WK correction; (0, 0) is the operation as `main` runs it).
    pub(super) fn print_pdf_to_file(
        path: &Path,
        output: &Path,
        media_box_shift: (f64, f64),
    ) -> Result<(), String> {
        static PRINT_JOB_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = PRINT_JOB_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _ = std::fs::remove_file(output);
        let path_string = path.display().to_string();
        objc2::rc::autoreleasepool(|_| {
            // SAFETY: AppKit's documented save-job print API. The no-panel operation runs synchronously;
            // the test never sends output to a printer.
            unsafe {
                let operation = print_operation_for(
                    &path_string,
                    "PDFKit placement test",
                    Some(output),
                    media_box_shift,
                )?;
                let _: () = msg_send![&operation, setShowsPrintPanel: Bool::NO];
                let _: () = msg_send![&operation, setShowsProgressPanel: Bool::NO];
                let ran: Bool = msg_send![&operation, runOperation];
                if !ran.as_bool() {
                    return Err("the PDFKit save-job print operation did not run".to_owned());
                }
            }
            Ok(())
        })?;
        if output.is_file() {
            Ok(())
        } else {
            Err("the PDFKit save-job print operation wrote no PDF".to_owned())
        }
    }

    /// Whether `view` or one of its subviews carries `identifier` as its accessibility identifier.
    /// The preview window marks one zero-sized view with its NSH window id; the print panel can then
    /// belong to that window regardless of where the focus moved while the PDF was made.
    pub(super) unsafe fn view_has_identifier(view: &AnyObject, identifier: &NSString) -> bool {
        // SAFETY: AppKit's documented view/accessibility API. The caller keeps this on the main thread;
        // the test that builds a view tree only reads objects it owns.
        unsafe {
            let own: Option<Retained<NSString>> = msg_send![view, accessibilityIdentifier];
            if own.is_some_and(|own| {
                let same: Bool = msg_send![&own, isEqualToString: identifier];
                same.as_bool()
            }) {
                return true;
            }
            let subviews: Option<Retained<AnyObject>> = msg_send![view, subviews];
            let Some(subviews) = subviews else {
                return false;
            };
            let count: usize = msg_send![&subviews, count];
            for index in 0..count {
                let child: Retained<AnyObject> = msg_send![&subviews, objectAtIndex: index];
                if view_has_identifier(&child, identifier) {
                    return true;
                }
            }
            false
        }
    }

    /// The app window whose content carries the preview marker of `window_id`, if it is still open.
    unsafe fn preview_window(window_id: &str) -> Result<Option<Retained<AnyObject>>, String> {
        // SAFETY: AppKit's documented application/window/view API, on the main thread.
        unsafe {
            let app_class =
                AnyClass::get(c"NSApplication").ok_or("AppKit has no NSApplication.")?;
            let app: Retained<AnyObject> = msg_send![app_class, sharedApplication];
            let wanted = NSString::from_str(&format!("print-window-identity:{window_id}"));
            let windows: Retained<AnyObject> = msg_send![&app, windows];
            let count: usize = msg_send![&windows, count];
            for index in 0..count {
                let window: Retained<AnyObject> = msg_send![&windows, objectAtIndex: index];
                let content: Option<Retained<AnyObject>> = msg_send![&window, contentView];
                if let Some(content) = content
                    && view_has_identifier(&content, &wanted)
                {
                    return Ok(Some(window));
                }
            }
            Ok(None)
        }
    }

    /// The preview window, or the sentence a closed one answers with: the print sheet has no fallback parent.
    pub(super) fn require_preview_window(
        window: Option<Retained<AnyObject>>,
    ) -> Result<Retained<AnyObject>, String> {
        window.ok_or_else(|| "The preview window is no longer available.".to_owned())
    }

    /// The system print panel for the PDF at `path`: A4/landscape-aware, no scaling, as a sheet of
    /// the preview window `window` names. Rejects/no-ops double-present if a sheet is already
    /// attached, keeps `handoff` alive until `printOperationDidRun:success:contextInfo:` fires,
    /// and resolves `Ok(true)` only when printed while live (`Ok(false)` on cancel or dismissal).
    pub(super) fn print_pdf(
        path: PathBuf,
        handoff: super::PrintJobDir,
        form: &str,
        window: Option<String>,
        request: super::PreviewRequest,
    ) -> Result<bool, String> {
        let path_str = path.display().to_string();
        let job_name = super::print_job_name(form);
        let (tx, rx) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            let mut handoff = Some(handoff);
            // SAFETY: AppKit's documented API, on the main thread.
            let presented = unsafe {
                (|| -> Result<bool, String> {
                    request.check()?;
                    let Some(window_id) = window.as_deref().filter(|id| !id.is_empty()) else {
                        return Err("The preview window is unknown.".to_owned());
                    };
                    let window = require_preview_window(preview_window(window_id)?)?;
                    let attached: Option<Retained<AnyObject>> = msg_send![&window, attachedSheet];
                    if !can_present_sheet(attached.is_some(), request.is_live())? {
                        return Ok(false);
                    }
                    let operation = print_operation(&path_str, &job_name)?;
                    request.check()?;
                    let mtm =
                        MainThreadMarker::new().ok_or("AppKit main thread is unavailable.")?;
                    let token = register_panel(
                        request.id.clone(),
                        ActiveMacPanel::PrintSheet(window.clone()),
                    );
                    let ivars = PrintDelegateIvars {
                        tx: RefCell::new(Some(tx.clone())),
                        request: request.clone(),
                        token: Cell::new(token),
                        handoff_dir: RefCell::new(handoff.take()),
                    };
                    let alloc = PrintOperationDelegate::alloc(mtm).set_ivars(ivars);
                    let delegate: Retained<PrintOperationDelegate> = msg_send![super(alloc), init];
                    let del_ptr: *const AnyObject =
                        (&*delegate as *const PrintOperationDelegate).cast();
                    ACTIVE_DELEGATES.with(|map| {
                        map.borrow_mut().insert(token, delegate);
                    });
                    let _: () = msg_send![
                        &operation,
                        runOperationModalForWindow: &*window,
                        delegate: del_ptr,
                        didRunSelector: Some(sel!(printOperationDidRun:success:contextInfo:)),
                        contextInfo: std::ptr::null_mut::<std::ffi::c_void>()
                    ];
                    Ok(true)
                })()
            };
            match presented {
                Ok(true) => {}
                Ok(false) => {
                    let _ = tx.send(Ok(false));
                }
                Err(error) => {
                    let _ = tx.send(Err(error));
                }
            }
        });
        rx.recv()
            .unwrap_or_else(|_| Err("The print panel ended without an answer.".to_owned()))
    }

    /// Presents a tracked `NSSavePanel` on the AppKit main thread so lock / sign-out / route leave
    /// cancels it immediately via [`dismiss_for_request`].
    pub(super) fn save_path(
        dialog: super::SaveDialog,
        request: super::PreviewRequest,
    ) -> Result<Option<PathBuf>, String> {
        if !request.is_live() {
            return Ok(None);
        }
        let (tx, rx) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            if !request.is_live() {
                let _ = tx.send(Ok(None));
                return;
            }
            let Some(class) = AnyClass::get(c"NSSavePanel") else {
                let _ = tx.send(Err("AppKit has no NSSavePanel.".to_owned()));
                return;
            };
            // SAFETY: AppKit's documented NSSavePanel API, on the main thread.
            unsafe {
                let panel: Retained<AnyObject> = msg_send![class, savePanel];
                let _: () = msg_send![&panel, setCanCreateDirectories: true];
                if let Some(name) = &dialog.file_name {
                    let _: () =
                        msg_send![&panel, setNameFieldStringValue: &*NSString::from_str(name)];
                }
                if let Some(title) = &dialog.title {
                    let _: () = msg_send![&panel, setTitle: &*NSString::from_str(title)];
                }
                if let Some(button) = &dialog.button_label {
                    let _: () = msg_send![&panel, setPrompt: &*NSString::from_str(button)];
                }
                if let Some(dir) = &dialog.directory {
                    let url = NSURL::fileURLWithPath(&NSString::from_str(&dir.to_string_lossy()));
                    let _: () = msg_send![&panel, setDirectoryURL: &*url];
                }
                let extensions: Vec<&str> = dialog
                    .filters
                    .iter()
                    .flat_map(|filter| filter.extensions.iter().map(String::as_str))
                    .collect();
                if !extensions.is_empty()
                    && let Some(ut_class) = AnyClass::get(c"UTType")
                {
                    let content_types: Vec<Retained<NSObject>> = extensions
                        .iter()
                        .filter_map(|ext| {
                            let ext = NSString::from_str(ext);
                            msg_send![ut_class, typeWithFilenameExtension: &*ext]
                        })
                        .collect();
                    if !content_types.is_empty() {
                        let array = NSArray::from_retained_slice(&content_types);
                        let _: () = msg_send![&panel, setAllowedContentTypes: &*array];
                    }
                }
                let token =
                    register_panel(request.id.clone(), ActiveMacPanel::SavePanel(panel.clone()));
                let chosen = panel.clone();
                let tx_done = RefCell::new(Some(tx));
                let handler = RcBlock::new(move |response: isize| {
                    unregister_panel(token);
                    let path = if response == 1 && request.is_live() {
                        let url: Option<Retained<NSURL>> = msg_send![&chosen, URL];
                        url.and_then(|u| u.path().map(|p| PathBuf::from(p.to_string())))
                    } else {
                        None
                    };
                    if let Some(tx) = tx_done.borrow_mut().take() {
                        let _ = tx.send(Ok(path));
                    }
                });
                let _: () = msg_send![&panel, beginWithCompletionHandler: &*handler];
            }
        });
        rx.recv()
            .unwrap_or_else(|_| Err("The save panel ended without an answer.".to_owned()))
    }

    /// Whether the preview window `window_id` names currently carries an attached sheet. The marker in its
    /// content tree identifies the window; there is no key-window fallback here either.
    pub(super) fn print_panel_shown_on(window_id: String) -> bool {
        let (tx, rx) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            // SAFETY: AppKit's documented application/window/view/sheet API, on the main thread.
            let shown = unsafe {
                let mut shown = false;
                if let Some(app_class) = AnyClass::get(c"NSApplication") {
                    let app: Retained<AnyObject> = msg_send![app_class, sharedApplication];
                    let wanted = NSString::from_str(&format!("print-window-identity:{window_id}"));
                    let windows: Retained<AnyObject> = msg_send![&app, windows];
                    let count: usize = msg_send![&windows, count];
                    for index in 0..count {
                        let window: Retained<AnyObject> = msg_send![&windows, objectAtIndex: index];
                        let content: Option<Retained<AnyObject>> = msg_send![&window, contentView];
                        let Some(content) = content else {
                            continue;
                        };
                        if view_has_identifier(&content, &wanted) {
                            let sheet: Option<Retained<AnyObject>> =
                                msg_send![&window, attachedSheet];
                            shown = sheet.is_some();
                            break;
                        }
                    }
                }
                shown
            };
            let _ = tx.send(shown);
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
    }

    /// Whether any app window currently carries an attached sheet. The print panel is the only sheet this
    /// preview flow opens; the probe is registered only in the test environment's agent path.
    pub(super) fn print_panel_shown() -> bool {
        let (tx, rx) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            // SAFETY: AppKit's documented window/sheet API, on the main thread.
            let shown = unsafe {
                let mut shown = false;
                if let Some(app_class) = AnyClass::get(c"NSApplication") {
                    let app: Retained<AnyObject> = msg_send![app_class, sharedApplication];
                    let windows: Retained<AnyObject> = msg_send![&app, windows];
                    let count: usize = msg_send![&windows, count];
                    for index in 0..count {
                        let window: Retained<AnyObject> = msg_send![&windows, objectAtIndex: index];
                        let sheet: Option<Retained<AnyObject>> = msg_send![&window, attachedSheet];
                        if sheet.is_some() {
                            shown = true;
                            break;
                        }
                    }
                }
                shown
            };
            let _ = tx.send(shown);
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
    }

    /// Ends the system's print sheet as cancelled. The agent cannot reach the sheet's own Cancel button:
    /// it is AppKit's panel, outside the app's semantic tree.
    pub(super) fn cancel_print_panel() -> bool {
        let (tx, rx) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            // SAFETY: AppKit's documented window/sheet API, on the main thread.
            let cancelled = unsafe {
                let mut cancelled = false;
                if let Some(app_class) = AnyClass::get(c"NSApplication") {
                    let app: Retained<AnyObject> = msg_send![app_class, sharedApplication];
                    let windows: Retained<AnyObject> = msg_send![&app, windows];
                    let count: usize = msg_send![&windows, count];
                    for index in 0..count {
                        let window: Retained<AnyObject> = msg_send![&windows, objectAtIndex: index];
                        let sheet: Option<Retained<AnyObject>> = msg_send![&window, attachedSheet];
                        if let Some(sheet) = sheet {
                            // NSModalResponseCancel = 0.
                            let _: () = msg_send![&window, endSheet: &*sheet, returnCode: 0isize];
                            cancelled = true;
                        }
                    }
                }
                cancelled
            };
            let _ = tx.send(cancelled);
        });
        rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
    }

    /// The text of the PDF at `path` as PDFKit reads it; empty when it cannot.
    #[cfg(any(test, debug_assertions, feature = "print-oracle"))]
    pub(super) fn pdf_text(path: &Path) -> String {
        // SAFETY: PDFKit's documented API; reading a document's text is not main-thread work.
        unsafe {
            let Some(class) = AnyClass::get(c"PDFDocument") else {
                return String::new();
            };
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.display().to_string()));
            let alloc: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
            let document: Option<Retained<AnyObject>> = msg_send![alloc, initWithURL: &*url];
            let Some(document) = document else {
                return String::new();
            };
            let text: Option<Retained<NSString>> = msg_send![&document, string];
            text.map(|text| text.to_string()).unwrap_or_default()
        }
    }
}

// ------------------------------------------------------------------------------------------------ what TSX calls

/// Where the save panel starts: the person's Documents folder when there is one. The home folder is std's: `$HOME` on
/// Unix, the profile folder on Windows (where `HOME` is usually not set).
fn documents() -> Option<PathBuf> {
    std::env::home_dir()
        .map(|home| home.join("Documents"))
        .filter(|folder| folder.is_dir())
}

/// A path given for a save is only honoured in a test environment (`EBIR_TEST_ENV`: every run, test and shot
/// recipe sets it), where it stands in for the save panel; anywhere else the person is asked. The launch-wide
/// `BIR_PRINT_SAVE_PATH` redirect is evidence tooling: debug builds and the print-oracle feature carry it;
/// plain release builds never read it merely because `EBIR_TEST_ENV` is set.
fn save_target(test_environment: bool, given: Option<&str>) -> Option<PathBuf> {
    let environment = save_target_environment(test_environment);
    save_target_choice(test_environment, given, environment.as_deref())
}

#[cfg(any(debug_assertions, feature = "print-oracle"))]
fn save_target_environment(test_environment: bool) -> Option<String> {
    test_environment
        .then(|| std::env::var("BIR_PRINT_SAVE_PATH").ok())
        .flatten()
}

#[cfg(not(any(debug_assertions, feature = "print-oracle")))]
fn save_target_environment(_test_environment: bool) -> Option<String> {
    None
}

/// Save as PDF's test seam: the explicit fixture path first, then the e2e launch's absolute evidence path.
fn save_target_choice(
    test_environment: bool,
    given: Option<&str>,
    environment: Option<&str>,
) -> Option<PathBuf> {
    given
        .filter(|path| test_environment && !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            environment
                .filter(|path| {
                    test_environment && !path.is_empty() && Path::new(path).is_absolute()
                })
                .map(PathBuf::from)
        })
}

/// `path` with the `.pdf` ending a save panel may have left off.
fn with_pdf_extension(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
    {
        path
    } else {
        path.with_extension("pdf")
    }
}

/// Prints `path` to `output` through the exact production macOS PDFKit `NSPrintSaveJob`
/// operation (with `WK_ORACLE_MEDIA_BOX_X_PT` / `WK_ORACLE_MEDIA_BOX_Y_PT`), without opening a
/// print panel or touching a physical printer. Compiled only in test/debug builds for the
/// macOS native print gate.
#[cfg(all(target_os = "macos", any(test, debug_assertions)))]
#[doc(hidden)]
pub fn macos_print_pdf_to_file_for_test(path: &Path, output: &Path) -> Result<(), String> {
    mac::print_pdf_to_file(
        path,
        output,
        (mac::WK_ORACLE_MEDIA_BOX_X_PT, mac::WK_ORACLE_MEDIA_BOX_Y_PT),
    )
}

/// The PDF of the document `key` shows now, its title, folder, request and form code (the document is the one the
/// window has: edits are applied as they come, in order). The renderer receives the immutable structured input,
/// never markup recovered from it.
async fn pdf_with<F: Future<Output = Result<Vec<u8>, String>>>(
    key: &str,
    render: impl FnOnce(PrintState, String) -> F,
) -> Result<(Vec<u8>, String, PathBuf, PreviewRequest, String), String> {
    let (input, title, dir, form, request) =
        snapshot_with_request(key).ok_or("The preview is closed.")?;
    let pdf = render(input, form.clone()).await?;
    request.check()?;
    Ok((pdf, title, dir, request, form))
}

async fn pdf_bytes_of(
    key: &str,
) -> Result<(Vec<u8>, String, PathBuf, PreviewRequest, String), String> {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "linux",
        target_os = "android",
        all(windows, target_env = "msvc")
    ))]
    {
        pdf_with(key, |input, form| async move {
            blocking(move || native_pdf_for(&input, &form))
                .await
                .map_err(|error| error.to_string())?
                .map(|(bytes, _, _, _)| bytes)
        })
        .await
    }
    #[cfg(not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "linux",
        target_os = "android",
        all(windows, target_env = "msvc")
    )))]
    {
        let _ = key;
        Err("Print and Save as PDF are not supported on this platform.".to_owned())
    }
}

/// The private native PDF handoff file used by iOS Print.
#[cfg(not(any(
    all(windows, target_env = "msvc"),
    target_os = "linux",
    target_os = "macos"
)))]
struct PrintPdf {
    path: PathBuf,
    form: String,
    request: PreviewRequest,
}

/// Make the preview's current PDF and write it in its private print-artifact folder.
#[cfg(not(any(
    all(windows, target_env = "msvc"),
    target_os = "linux",
    target_os = "macos"
)))]
async fn pdf_for(key: &str) -> Result<PrintPdf, String> {
    let (pdf, _title, dir, request, form) = pdf_bytes_of(key).await?;
    let path = write_pdf(&dir, &form, &pdf)
        .map_err(|error| format!("Could not write the PDF: {error}"))?;
    Ok(PrintPdf {
        path,
        form,
        request,
    })
}

/// The print preview's door to the desktop: what the preview window (`screens/print`) and its host call.
/// NSH has no print API, so the system print panel, the PDF and the live document are this crate's own.
#[module]
pub struct Print;

#[module]
impl Print {
    /// Hears every preview event until the returned function is called: a sheet to open (or to focus), a newer
    /// document for an open one, a device that has no window for it. One host listens at a time; the latest wins.
    pub fn listen(
        #[args(event)] listener: Callback<PrintEvent>,
        _system: nsh_core::prelude::System,
    ) -> Stop {
        // Android's retired preview workspace was data_dir()/tmp/ebirforms-print-<pid>.
        #[cfg(target_os = "android")]
        if let Some(data_dir) = &_system.data_dir {
            sweep_stale(&data_dir.join("tmp"), process_alive);
        }
        // Today's: a PDF a process that died left in cache/ebirforms-print.
        #[cfg(target_os = "android")]
        crate::print_android::clear_cache_at_start();
        #[cfg(all(
            not(target_os = "android"),
            any(unix, all(windows, target_env = "msvc"))
        ))]
        sweep_stale(&std::env::temp_dir(), process_alive);
        let id = install(Rc::new(HostBackend { listener }));
        Stop::new(move || uninstall(id))
    }

    /// The window of the form code `key` closed (or could not open): forgets its preview and deletes its files.
    pub fn closed(key: String, _cx: nsh_core::prelude::CallCx<'_>) {
        #[cfg(target_os = "android")]
        _cx.start(crate::print_android::close());
        forget(&key);
    }

    /// Whether this exact document still belongs to the current session.
    pub fn current(key: String, request_id: String) -> bool {
        STATE.with(|state| {
            state
                .borrow()
                .previews
                .get(&key)
                .is_some_and(|open| open.request.id == request_id && open.request.is_live())
        })
    }

    /// Whether this exact native-preview request's system print sheet is up (iOS, and Android's system print preview;
    /// false elsewhere). The sheet itself is the system's, outside the app's semantic tree, so this is how the host knows
    /// the preview really opened.
    pub fn native_shown(request_id: String) -> bool {
        native_shown(&request_id)
    }

    /// Whether the system print panel is currently shown on `window` (or any window when `None`).
    pub fn panel_shown(window: Option<String>) -> bool {
        match window.filter(|value| !value.trim().is_empty()) {
            Some(window) => print_panel_shown_on(window),
            None => print_panel_shown(),
        }
    }

    /// Ends only this request; a late callback must not close its replacement.
    pub fn closed_request(key: String, request_id: String, cx: nsh_core::prelude::CallCx<'_>) {
        if Self::current(key.clone(), request_id) {
            Self::closed(key, cx);
        }
    }

    /// Revokes the session, including requests whose open events have not reached the host yet.
    pub fn reset(_cx: nsh_core::prelude::CallCx<'_>) {
        remove_all();
        #[cfg(target_os = "android")]
        _cx.start(crate::print_android::close());
    }

    /// A background lock that keeps the system print UI over the app (Android): forgets the preview of `key` as `closed`
    /// does, but this request's shown system preview stays with its job and PDF for the print framework, so Save as PDF
    /// or a print the person is in the middle of still finishes. A request that is not the shown preview closes as before.
    pub fn kept_through_lock(key: String, request_id: String, _cx: nsh_core::prelude::CallCx<'_>) {
        if !Self::current(key.clone(), request_id.clone()) {
            return;
        }
        #[cfg(target_os = "android")]
        if !crate::print_android::keep_through_lock(&request_id) {
            _cx.start(crate::print_android::close());
        }
        #[cfg(not(target_os = "android"))]
        let _ = request_id;
        forget(&key);
    }

    /// Shell's report of an Android lifecycle change (`active`, `inactive`, `background`), made before the lock it may
    /// cause. At the edge to the background: `kept` (the system print UI's own next screen covers the app, or its job was
    /// submitted: the lock keeps it), `left` (the person left the preview: it ends and the app's task is removed), else
    /// `none`. Always `none` off Android.
    pub fn lifecycle_native(now: String, _cx: nsh_core::prelude::CallCx<'_>) -> String {
        #[cfg(target_os = "android")]
        {
            let (answer, work) = crate::print_android::lifecycle(&now);
            _cx.start(work);
            answer.to_owned()
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = now;
            "none".to_owned()
        }
    }

    /// `reset` for the lock that kept a preview: revokes the session but leaves the kept preview to the print framework.
    pub fn reset_keeping_native(_cx: nsh_core::prelude::CallCx<'_>) {
        remove_all();
        #[cfg(target_os = "android")]
        _cx.start(crate::print_android::close_unkept());
    }

    /// Any other lock (Android): a preview kept by an earlier background lock is disposed as a close disposes it if it is
    /// still unsubmitted, or left to finish if the person already sent it.
    pub fn release_kept_native(_cx: nsh_core::prelude::CallCx<'_>) {
        #[cfg(target_os = "android")]
        _cx.start(crate::print_android::release_kept());
    }

    /// The app is unlocked again (Android): a kept preview the print framework is done with, or that stayed unsubmitted
    /// past its limit, is disposed now.
    pub fn sweep_kept_native(_cx: nsh_core::prelude::CallCx<'_>) {
        #[cfg(target_os = "android")]
        _cx.start(crate::print_android::sweep_kept());
    }

    /// Prints this exact native-preview request, refusing a late event from a previous session.
    pub async fn print_request(key: String, request_id: String) -> Result<(), String> {
        if !Self::current(key.clone(), request_id) {
            return Err("The preview is closed or was replaced.".to_owned());
        }
        Self::print(key, None).await.map(|_| ())
    }

    /// Whether this device previews in the system's print sheet (iOS) instead of a preview window: the host calls
    /// [`Print::print`] when a preview opens, then [`Print::closed`].
    pub fn previews_natively() -> bool {
        previews_natively()
    }

    /// Android uses a native system preview instead of a desktop window.
    pub fn native_preview() -> bool {
        cfg!(target_os = "android")
    }

    /// Opens Android's system print preview for the retained sheet snapshot, and settles once the print framework has
    /// finished with it (printed, cancelled or failed) or the preview was closed or replaced. While it is up,
    /// [`Print::native_shown`] answers true for `request_id`.
    pub async fn open_native(key: String, request_id: String) -> Result<(), String> {
        if !Self::current(key.clone(), request_id.clone()) {
            return Err("The preview is closed or was replaced.".to_owned());
        }
        #[cfg(target_os = "android")]
        {
            let generation = crate::print_android::generation();
            let (input, _, _, form, request) =
                snapshot_with_request(&key).ok_or("The print preview is no longer available.")?;
            let pdf_form = form.clone();
            let (pdf, width, height, page_count) =
                blocking(move || native_pdf_for(&input, &pdf_form))
                    .await
                    .map_err(|error| error.to_string())??;
            // PrintManager.print's job name is the form number only; no window or sheet title is a print name.
            crate::print_android::preview(
                pdf,
                width,
                height,
                page_count,
                print_job_name(&form),
                generation,
                request,
                request_id,
            )
            .await
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (key, request_id);
            Err("Native system preview is available on Android only.".to_owned())
        }
    }

    /// Takes down the system print sheet if one is up (iOS; elsewhere nothing): a lock or sign-out must not leave a
    /// taxpayer's return on screen.
    pub fn dismiss_native() {
        #[cfg(target_os = "ios")]
        ios_print::dismiss();
    }

    /// The sheets of `key` as committed-sheet `PageOps`: the single data geometry path every preview draws.
    pub async fn sheet_ops(key: String) -> Result<SheetOpsDocument, String> {
        let (input, _, _, form) = snapshot(&key).ok_or("The preview is closed.")?;
        blocking(move || sheet_ops_document_for(&input, &form))
            .await
            .map_err(|error| error.to_string())?
    }

    /// Prints the preview of `key`. macOS: makes the PDF of its document, then shows the system print panel (A4, no
    /// scaling) as a sheet of the preview window `window` names, and resolves once the panel is up. Windows: shows the
    /// system print dialog, then prints the document by the PDF's page rule, and resolves once the job is with the
    /// printer (or the dialog was cancelled). iOS: writes the final native PDF, then shows the system print sheet with its page
    /// previews, and resolves once the sheet is dismissed or finished. The answer is `false` when the system says the
    /// person cancelled, `true` when the job or panel finished; systems without a cancel result answer `true`.
    /// Rejects with a sentence.
    pub async fn print(key: String, window: Option<String>) -> Result<bool, String> {
        logged("Print", print_now(key, window).await)
    }

    /// Saves the PDF of `key`'s document: asks where with the system save panel and resolves with the path it
    /// wrote, or null when the person cancelled. A path given stands in for the panel in a test environment
    /// (EBIR_TEST_ENV) and is ignored anywhere else.
    pub async fn save_pdf(
        key: String,
        test_path: Option<String>,
    ) -> Result<Option<String>, String> {
        logged("Save as PDF", save_pdf_now(key, test_path).await)
    }

    /// The person pressed Cancel on the preview's wait for `what` ("Print", "Save as PDF"): a panel that never answered
    /// leaves the wait open for ever, so the preview offers a way out, and the app's log says it was used.
    pub fn stopped_waiting(what: String) {
        #[cfg(all(windows, target_env = "msvc"))]
        if what == "Print"
            && let Some(cancel) = WINDOWS_PRINT_CANCEL
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .as_ref()
        {
            cancel.cancel();
        }
        tracing::warn!("{what}: the person stopped waiting for it to finish");
    }

    /// One page of the PDF at `path` rasterized by Poppler as base64 PNG, for rendered
    /// parity checks in the test environment. Release builds do not expose arbitrary
    /// file reads to the UI, and even debug builds refuse this outside `EBIR_TEST_ENV`.
    #[cfg(all(target_os = "linux", any(test, debug_assertions)))]
    pub async fn raster_pdf_for_test(path: String, page: u32, dpi: f64) -> Result<String, String> {
        if !crate::door::test_environment() {
            return Err("PDF raster probes are available only in the test environment.".to_owned());
        }
        blocking(move || {
            let pdf_path = PathBuf::from(&path);
            if !pdf_path.is_file() {
                return Err("The PDF to rasterize does not exist.".to_owned());
            }
            if page == 0 || page > 1000 {
                return Err("The PDF page is outside the probe's range.".to_owned());
            }
            if !dpi.is_finite() || !(24.0..=300.0).contains(&dpi) {
                return Err("The PDF raster resolution is outside the probe's range.".to_owned());
            }
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0);
            let dir = print_work_dir().join(format!("raster-probe-{}-{stamp}", std::process::id()));
            private_dir(&dir).map_err(|error| error.to_string())?;
            let _cleanup = PrintJobDir(dir.clone());
            let prefix = dir.join("page");
            let page_text = page.to_string();
            let dpi_text = format!("{dpi}");
            let output = std::process::Command::new("pdftoppm")
                .arg("-f")
                .arg(&page_text)
                .arg("-l")
                .arg(&page_text)
                .arg("-singlefile")
                .arg("-r")
                .arg(&dpi_text)
                .arg("-png")
                .arg(&pdf_path)
                .arg(&prefix)
                .output()
                .map_err(|error| format!("Poppler could not start: {error}"))?;
            if !output.status.success() {
                return Err(format!(
                    "Poppler could not rasterize the PDF: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                ));
            }
            let png = std::fs::read(dir.join("page.png"))
                .map_err(|error| format!("Poppler wrote no raster: {error}"))?;
            use base64::Engine as _;
            Ok(base64::engine::general_purpose::STANDARD.encode(png))
        })
        .await
        .map_err(|error| error.to_string())?
    }

    /// What the PDF at `path` holds: pages, size, bytes of drawing, and (macOS) the text the system reads in it.
    /// A probe for tests and checks; release builds do not expose arbitrary file reads to the UI.
    #[cfg(any(test, debug_assertions))]
    pub fn inspect_pdf(path: String) -> Result<PdfProbe, String> {
        probe_pdf(Path::new(&path))
    }
}

/// Cancels the system's print sheet (macOS: AppKit's; iOS: UIKit's) and answers whether a sheet was ended. Other
/// platforms have no such sheet here and answer false. Registered for the agent because the sheet is outside its semantic tree.
pub(crate) fn cancel_print_panel() -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::cancel_print_panel()
    }
    #[cfg(not(target_os = "macos"))]
    {
        cancel_native_print_panel()
    }
}

/// Asserts that the saved PDF at `path` is exactly the current preview's final native PDF bytes.
/// Returns its byte length and SHA-256; a mismatch is the agent step's failure.
pub(crate) fn assert_print_pdf(key: String, path: String) -> Result<(usize, String), String> {
    let (input, _, _, form) = snapshot(&key).ok_or("The print preview is no longer available.")?;
    assert_pdf_bytes_match(
        &input,
        &form,
        Path::new(&path),
        "saved PDF",
        "saved PDF",
        "saved",
    )
}

/// Whether the system's print sheet is up. The panel itself is AppKit's, outside the app's semantic tree.
pub(crate) fn print_panel_shown() -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::print_panel_shown()
    }
    #[cfg(all(windows, target_env = "msvc"))]
    {
        windows::print_dialog_open()
    }
    #[cfg(not(any(target_os = "macos", all(windows, target_env = "msvc"))))]
    {
        native_print_panel_shown()
    }
}

/// Whether the system's print sheet is up on the preview window `window` names. Other platforms answer false.
pub(crate) fn print_panel_shown_on(window: String) -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::print_panel_shown_on(window)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = window;
        false
    }
}

/// How a native Windows print ended. Cancellation maps to `Ok(false)` at `Print::print`.
#[cfg(all(windows, target_env = "msvc"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrintEnd {
    Printed,
    Cancelled,
}

#[cfg(all(windows, target_env = "msvc"))]
fn print_end_result(result: Result<PrintEnd, String>, live: bool) -> Result<bool, String> {
    match result? {
        PrintEnd::Cancelled => Ok(false),
        PrintEnd::Printed if !live => Ok(false),
        PrintEnd::Printed => Ok(true),
    }
}

#[cfg(all(windows, target_env = "msvc"))]
async fn dialog_owner(key: &str) -> Result<isize, String> {
    let preview = windows_print::preview_owner(key);
    let presenting = if preview.is_none() {
        nsh_core::prelude::run_on_main_thread(|| {
            nsh_platform_windows::presenting_window().map(|window| window.0 as isize)
        })
        .await
        .map_err(|error| format!("The print preview window could not be found: {error}"))?
    } else {
        None
    };
    windows_print::choose_dialog_owner(key, preview, presenting)
        .ok_or_else(|| "The print preview window could not be found.".to_owned())
}

/// One synchronous liveness step shared by the watcher and its unit test.
#[cfg(all(windows, target_env = "msvc"))]
fn cancel_if_preview_dead(request: &PreviewRequest, cancel: &windows::PrintCancel) -> bool {
    if request.is_live() {
        false
    } else {
        cancel.cancel();
        true
    }
}

/// While the print worker is inside banded spooler writes, revoke the job if its preview is closed
/// or replaced. Cancellation remains cooperative: the worker checks the token before every band.
#[cfg(all(windows, target_env = "msvc"))]
fn watch_preview_liveness(
    request: PreviewRequest,
    cancel: windows::PrintCancel,
    done: Arc<AtomicBool>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            if cancel_if_preview_dead(&request, &cancel) || cancel.cancelled() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    })
}

/// Windows' native sheet print: the system dialog chooses printer/settings, then the committed sheet
/// is painted to rasters and banded into the printer DC. Runs inside `blocking`, never on the UI thread.
#[cfg(all(windows, target_env = "msvc"))]
fn native_windows_print(
    form: &str,
    _title: &str,
    input: &PrintState,
    owner: isize,
    cancel: windows::PrintCancel,
    request: PreviewRequest,
) -> Result<PrintEnd, String> {
    use ::windows::Win32::Foundation::HWND;
    use ::windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

    let _one = WINDOWS_PRINT_ONE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    struct ActiveWindowsPrintCancel;
    impl Drop for ActiveWindowsPrintCancel {
        fn drop(&mut self) {
            *WINDOWS_PRINT_CANCEL
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        }
    }
    *WINDOWS_PRINT_CANCEL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(cancel.clone());
    let _active_cancel = ActiveWindowsPrintCancel;
    if owner == 0 {
        return Err("The print preview window could not be found.".to_owned());
    }
    if !request.is_live() {
        return Ok(PrintEnd::Cancelled);
    }
    let ops = native_pages_for(input)?;
    let pages = u32::try_from(ops.len()).map_err(|_| "The sheet has too many pages.".to_owned())?;
    // SAFETY: this worker thread becomes a single-threaded COM apartment for the common dialog, balanced below.
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return Err("Could not start printing (COM).".to_owned());
    }
    let result = (|| {
        let hwnd = HWND(owner as *mut std::ffi::c_void);
        if !request.is_live() {
            return Ok(PrintEnd::Cancelled);
        }
        let Some(choice) = windows::choose_printer(hwnd, pages)? else {
            return Ok(PrintEnd::Cancelled);
        };
        if cancel.cancelled() || !request.is_live() {
            return Ok(PrintEnd::Cancelled);
        }
        let mut settings = choice.settings;
        settings.job_name = print_job_name(form);
        settings.cancel = cancel.clone();
        let done = Arc::new(AtomicBool::new(false));
        let watcher = watch_preview_liveness(request.clone(), cancel.clone(), Arc::clone(&done));
        let outcome = windows::print_to(&choice.printer, &settings, &ops);
        done.store(true, Ordering::Relaxed);
        let _ = watcher.join();
        if !request.is_live() {
            return Ok(PrintEnd::Cancelled);
        }
        match outcome? {
            windows::PrintOutcome::Cancelled => Ok(PrintEnd::Cancelled),
            windows::PrintOutcome::Printed(report) => {
                tracing::debug!(
                    printer = %report.printer,
                    pages = report.pages,
                    bands = report.bands,
                    dpi_x = report.dpi_x,
                    dpi_y = report.dpi_y,
                    "native Windows print spooled"
                );
                Ok(PrintEnd::Printed)
            }
        }
    })();
    // SAFETY: the apartment begun above.
    unsafe { CoUninitialize() };
    result
}

/// [`Print::print`]'s work.
async fn print_now(key: String, window: Option<String>) -> Result<bool, String> {
    #[cfg(all(windows, target_env = "msvc"))]
    let _ = &window;
    #[cfg(all(windows, target_env = "msvc"))]
    {
        let Some((input, title, _, form, request)) = snapshot_with_request(&key) else {
            return Ok(false);
        };
        if !request.is_live() {
            return Ok(false);
        }
        let owner = match dialog_owner(&key).await {
            Ok(owner) => owner,
            Err(error) if !request.is_live() => {
                tracing::info!(%error, "Print cancelled because the preview closed before the dialog");
                return Ok(false);
            }
            Err(error) => return Err(error),
        };
        if !request.is_live() {
            return Ok(false);
        }
        let cancel = windows::PrintCancel::default();
        let print_request = request.clone();
        let result = match blocking(move || {
            native_windows_print(&form, &title, &input, owner, cancel, print_request)
        })
        .await
        {
            Ok(result) => result,
            Err(error) => Err(error.to_string()),
        };
        print_end_result(result, request.is_live())
    }
    #[cfg(target_os = "linux")]
    {
        let (input, preview_title, _, sheet_form, request) =
            snapshot_with_request(&key).ok_or("The preview is closed.")?;
        let job_dir = print_work_dir().join(artifact_stem(&sheet_form));
        let _cleanup = PrintJobDir(job_dir.clone());
        let form = sheet_form.clone();
        let pages_input = input.clone();
        let pages = blocking(move || native_pages_for(&pages_input))
            .await
            .map_err(|error| error.to_string())??;
        let pdf_input = input.clone();
        let pdf_form = sheet_form.clone();
        let pdf_pages = pages.clone();
        let (pdf, width, height, _page_count) =
            blocking(move || native_pdf_pages_for(&pdf_input, &pdf_form, &pdf_pages))
                .await
                .map_err(|error| error.to_string())??;
        let path = write_pdf(&job_dir, &sheet_form, &pdf)
            .map_err(|error| format!("Could not write the PDF: {error}"))?;
        drop(pdf);
        request.check()?;
        blocking(move || {
            linux_print::print_pdf(
                path,
                width,
                height,
                &form,
                window,
                preview_title,
                request,
                pages,
            )
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(target_os = "macos")]
    {
        let (pdf, _title, _dir, request, form) = pdf_bytes_of(&key).await?;
        let job_dir = artifact_dir(&print_work_dir(), &artifact_stem(&form));
        let path = write_pdf(&job_dir, &form, &pdf)
            .map_err(|error| format!("Could not write the PDF: {error}"))?;
        drop(pdf);
        request.check()?;
        let handoff = PrintJobDir(job_dir);
        blocking(move || mac::print_pdf(path, handoff, &form, window, request))
            .await
            .map_err(|error| error.to_string())?
    }
    #[cfg(not(any(
        all(windows, target_env = "msvc"),
        target_os = "linux",
        target_os = "macos"
    )))]
    {
        let pdf = pdf_for(&key).await?;
        blocking(move || platform_print(&pdf.path, &pdf.form, window, pdf.request))
            .await
            .map_err(|error| error.to_string())?
    }
}

/// Write already rendered Save as PDF bytes only when a destination exists. A cancelled panel
/// reaches this with `None`, so neither a private handoff nor a user-visible file is written.
fn write_saved_pdf(target: Option<PathBuf>, pdf: &[u8]) -> Result<Option<String>, String> {
    let Some(target) = target else {
        return Ok(None);
    };
    std::fs::write(&target, pdf).map_err(|error| format!("Could not save the PDF: {error}"))?;
    Ok(Some(target.display().to_string()))
}

/// [`Print::save_pdf`]'s work.
async fn save_pdf_now(key: String, test_path: Option<String>) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let (input, title, _dir, form, request) =
            snapshot_with_request(&key).ok_or("The preview is closed.")?;
        let target = match save_target(crate::door::test_environment(), test_path.as_deref()) {
            Some(path) => Some(path),
            None => {
                if !request.is_live() {
                    return Ok(None);
                }
                let mut dialog = SaveDialog::new()
                    .file_name(format!("{}.pdf", file_stem(&title)))
                    .filter(FileFilter::new("PDF", ["pdf"]))
                    .title("Save as PDF")
                    .button_label("Save");
                if let Some(folder) = documents() {
                    dialog = dialog.directory(folder);
                }
                let save_request = request.clone();
                let picked = blocking(move || mac::save_path(dialog, save_request))
                    .await
                    .map_err(|error| error.to_string())?;
                match picked {
                    Ok(Some(path)) => Some(with_pdf_extension(path)),
                    Ok(None) => None,
                    Err(error) => return Err(format!("The save panel could not open: {error}")),
                }
            }
        };
        request.check()?;
        let Some(target) = target else {
            return Ok(None);
        };
        let (pdf, _, _, _) = blocking(move || native_pdf_for(&input, &form))
            .await
            .map_err(|error| error.to_string())??;
        request.check()?;
        write_saved_pdf(Some(target), &pdf)
    }
    #[cfg(not(target_os = "macos"))]
    {
        // Render in memory first. Unlike Print, Save as PDF has no private handoff: the first byte on
        // disk is the destination chosen in the panel, and cancelling the panel writes nothing.
        let (pdf, title, _dir, request, _form) = pdf_bytes_of(&key).await?;
        let target = match save_target(crate::door::test_environment(), test_path.as_deref()) {
            Some(path) => Some(path),
            None => {
                let mut dialog = SaveDialog::new()
                    .file_name(format!("{}.pdf", file_stem(&title)))
                    .filter(FileFilter::new("PDF", ["pdf"]))
                    .title("Save as PDF")
                    .button_label("Save");
                if let Some(folder) = documents() {
                    dialog = dialog.directory(folder);
                }
                #[cfg(all(windows, target_env = "msvc"))]
                let picked = {
                    let owner = dialog_owner(&key).await.unwrap_or(0);
                    if !request.is_live() {
                        return Ok(None);
                    }
                    blocking(move || windows_print::save_path_owned(dialog, owner))
                        .await
                        .map_err(|error| error.to_string())?
                };
                #[cfg(target_os = "linux")]
                let picked = {
                    if !request.is_live() {
                        return Ok(None);
                    }
                    let save_request = request.clone();
                    let preview_title = title.clone();
                    blocking(move || {
                        linux_print::save_path(dialog, None, preview_title, save_request)
                    })
                    .await
                    .map_err(|error| error.to_string())?
                };
                #[cfg(not(any(all(windows, target_env = "msvc"), target_os = "linux")))]
                let picked = nsh_core::prelude::pick_save_path(dialog).await;
                match picked {
                    Ok(Some(path)) => Some(with_pdf_extension(path)),
                    Ok(None) => None,
                    Err(error) => return Err(format!("The save panel could not open: {error}")),
                }
            }
        };
        request.check()?;
        write_saved_pdf(target, &pdf)
    }
}

/// `result` as it is, with a failure also written to the app's log file: the preview shows the person the sentence,
/// the log keeps it for support. `what` names the button ("Print", "Save as PDF"). A cancel is no failure.
fn logged<T>(what: &str, result: Result<T, String>) -> Result<T, String> {
    if let Err(error) = &result {
        tracing::warn!("{what} failed: {error}");
    }
    result
}

fn forget(key: &str) {
    STATE.with(|state| state.borrow_mut().close(key));
}

/// The app quits: every preview of this engine thread is forgotten and its folder (`ebirforms-print-<pid>`) deleted. The door's
/// `shutdown` calls it; a quit that skips it leaves the folder to the next start's sweep.
pub(crate) fn remove_all() {
    #[cfg(target_os = "android")]
    crate::print_android::invalidate();
    let _ = STATE.try_with(|state| state.borrow_mut().close_all());
}

#[cfg(test)]
mod print_state_tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn capture_rect_covers_exact_a4_without_clipping() {
        let (width, height) = capture_size();
        assert_eq!(width, f64::from(PAPER_WIDTH_PT) * CSS_PER_PT);
        assert_eq!(height, f64::from(PAPER_HEIGHT_PT) * CSS_PER_PT);
        let (rect_width, rect_height) = capture_rect_size();
        assert_eq!(rect_width, width.ceil());
        assert_eq!(rect_height, height.ceil());
        assert!(rect_width >= width);
        assert!(rect_height >= height);
        assert!(rect_width - width < 1.0);
        assert!(rect_height - height < 1.0);
    }

    fn print_state(revision: u64, values: &[(&str, &str)]) -> PrintState {
        let fields = values
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect::<BTreeMap<_, _>>();
        PrintState::new("2551q-2018", revision, fields, None, false).expect("print state")
    }

    /// A key no other test uses (every test thread has its own state, but the folders are shared).
    fn key() -> String {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        format!(
            "T{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        )
    }

    /// Hears events.
    #[derive(Default)]
    struct Recorder {
        events: std::cell::RefCell<Vec<PrintEvent>>,
    }

    impl Backend for Recorder {
        fn emit(&self, event: PrintEvent) {
            self.events.borrow_mut().push(event);
        }
    }

    fn kinds(recorder: &Recorder) -> Vec<PrintEventKind> {
        recorder
            .events
            .borrow()
            .iter()
            .map(|event| event.kind)
            .collect()
    }

    /// A thread's state with a recorder as its host and its folders in a temp folder.
    fn host(folder: &Path) -> std::rc::Rc<Recorder> {
        STATE.with(|state| state.borrow_mut().root = folder.to_path_buf());
        let recorder = std::rc::Rc::new(Recorder::default());
        install(recorder.clone());
        recorder
    }

    /// A synthetic two-page Folio HTML fixture used by the macOS WKWebView oracle tests.
    fn html_sheet_doc(fields: &[&str]) -> String {
        html_sheet_doc_with(fields, |_, input| input)
    }

    fn html_sheet_doc_with(fields: &[&str], place: impl Fn(usize, String) -> String) -> String {
        let inputs: String = fields
            .iter()
            .enumerate()
            .map(|(i, value)| {
                place(
                    i,
                    format!("<input type=\"text\" class=\"fi fh4\" id=\"f{i}\" value=\"{value}\">"),
                )
            })
            .collect();
        let raw = format!(
            "<html><head><style>@page {{ size: 612pt 936pt; }}</style></head><body><div class=\"page page-1\">{inputs}</div><div class=\"page page-2\"></div></body></html>"
        );
        bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html(&raw))
    }

    /// Windows: native PDF generation produces one A4 page per committed sheet.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_makes_the_pdf_one_a4_page_per_sheet() {
        let input = print_state(
            1,
            &[
                ("frm2551Q:txtTaxpayerName", "Juana Santos"),
                ("frm2551Q:txtTIN1", "000"),
                ("frm2551Q:txtTIN2", "123"),
                ("frm2551Q:txtTIN3", "453"),
                ("frm2551Q:txtBranchCode", "00000"),
            ],
        );
        let (pdf, _, _, pages) = native_pdf_for(&input, "2551Q").expect("the native PDF");
        let folder = tempfile::tempdir().expect("temp");
        let path = folder.path().join("preview.pdf");
        std::fs::write(&path, &pdf).expect("write");
        let probe = probe_pdf(&path).expect("probe");
        assert_eq!(probe.pages as usize, pages, "{probe:?}");
        assert!(
            (probe.width_pt - 595.28).abs() < 1.5 && (probe.height_pt - 841.89).abs() < 1.5,
            "{probe:?}"
        );
        assert!(probe.content_bytes > 0, "blank pages: {probe:?}");
    }

    /// Windows: Save as PDF for 2550M and 1701Q writes native A4 PDFs with the committed page counts.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_save_as_pdf_produces_a4_for_2550m_and_1701q() {
        let folder = tempfile::tempdir().expect("temp");
        for (form, slug, expected_pages) in
            [("2550M", "2550m-2007", 2u32), ("1701Q", "1701q-2018", 2u32)]
        {
            let input = PrintState::new(slug, 1, std::collections::BTreeMap::new(), None, false)
                .unwrap_or_else(|error| panic!("{form}: {error}"));
            let (pdf, _, _, pages) =
                native_pdf_for(&input, form).unwrap_or_else(|error| panic!("{form}: {error}"));
            let dest = folder.path().join(format!("{form}.pdf"));
            let saved = write_saved_pdf(Some(dest.clone()), &pdf).expect("save pdf");
            assert_eq!(saved, Some(dest.display().to_string()));
            let probe = probe_pdf(&dest).expect("probe saved pdf");
            assert_eq!(probe.pages, expected_pages, "{form}: {probe:?}");
            assert_eq!(probe.pages as usize, pages, "{form}: {probe:?}");
            assert!(
                (probe.width_pt - 595.28).abs() < 1.5 && (probe.height_pt - 841.89).abs() < 1.5,
                "{form}: {probe:?}"
            );
            assert!(probe.content_bytes > 0, "{form}: blank pages: {probe:?}");
            println!(
                "SAVE_AS_PDF_PROOF {form}: pages={} width_pt={:.2} height_pt={:.2} bytes={}",
                probe.pages,
                probe.width_pt,
                probe.height_pt,
                pdf.len()
            );
        }
    }

    /// Windows: closing or replacing a preview cancels an in-flight PrintCancel token.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_cancel_if_preview_dead_cancels_print_token() {
        let folder = tempfile::tempdir().expect("temp");
        let mut state = State::new(folder.path().join("print"));
        state
            .request(
                "2550M",
                "BIR Form 2550M".to_owned(),
                print_state(1, &[]),
                "2550M",
            )
            .expect("open");
        let request = state.previews["2550M"].request.clone();
        let cancel = windows::PrintCancel::default();
        assert!(!cancel_if_preview_dead(&request, &cancel));
        assert!(!cancel.cancelled());
        state.close_all();
        assert!(cancel_if_preview_dead(&request, &cancel));
        assert!(cancel.cancelled());
    }

    /// Windows: cancellation stays distinct from printed and error at the Print::print boundary.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn print_answer_keeps_cancelled_distinct_from_printed_and_error() {
        assert!(print_end_result(Ok(PrintEnd::Printed), true).unwrap());
        assert!(!print_end_result(Ok(PrintEnd::Printed), false).unwrap());
        assert!(!print_end_result(Ok(PrintEnd::Cancelled), true).unwrap());
        assert!(print_end_result(Err("spooler refused".to_owned()), true).is_err());
    }

    /// Windows: the background liveness watcher cancels a spooling job on preview close or replace.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn the_liveness_watcher_cancels_a_job_when_the_preview_dies() {
        let folder = tempfile::tempdir().expect("temp");
        let mut state = State::new(folder.path().join("print"));
        state
            .request(
                "2550M",
                "BIR Form 2550M".to_owned(),
                print_state(1, &[]),
                "2550M",
            )
            .expect("open");

        // Replace on the same key revokes the old request and triggers the watcher.
        let replaced_request = state.previews["2550M"].request.clone();
        let cancel_replace = windows::PrintCancel::default();
        let done_replace = Arc::new(AtomicBool::new(false));
        let watcher_replace = watch_preview_liveness(
            replaced_request,
            cancel_replace.clone(),
            Arc::clone(&done_replace),
        );
        state
            .request(
                "2550M",
                "BIR Form 2550M".to_owned(),
                print_state(2, &[("frm2551Qv2018:txtTIN1", "111")]),
                "2550M",
            )
            .expect("replace");
        watcher_replace.join().expect("replace liveness watcher");
        assert!(cancel_replace.cancelled());

        // Closing the preview revokes the active request and triggers the watcher.
        let closed_request = state.previews["2550M"].request.clone();
        let cancel_close = windows::PrintCancel::default();
        let done_close = Arc::new(AtomicBool::new(false));
        let watcher_close = watch_preview_liveness(
            closed_request,
            cancel_close.clone(),
            Arc::clone(&done_close),
        );
        state.close("2550M");
        watcher_close.join().expect("close liveness watcher");
        assert!(cancel_close.cancelled());
    }

    /// Windows: draft keys not present in privacy-safe titles fall back to the presenting window.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_choose_dialog_owner_falls_back_to_presenting_window_for_draft_keys() {
        assert_eq!(
            windows_print::choose_dialog_owner("2551Q", Some(41), Some(99)),
            Some(41)
        );
        assert_eq!(
            windows_print::choose_dialog_owner("draft-42", None, Some(99)),
            Some(99)
        );
        assert_eq!(
            windows_print::choose_dialog_owner("draft-42", None, None),
            None
        );
    }

    /// Windows: Save as PDF renders via pdf_bytes_of/finalize_native_pdf, writes nothing before a
    /// destination is chosen (including cancel), and writes the exact native_pdf_for bytes.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_save_as_pdf_writes_exact_native_pdf_and_nothing_before_dialog() {
        let folder = tempfile::tempdir().expect("temp folder");
        let input = print_state(
            1,
            &[
                ("frm2551Qv2018:txtTIN1", "000"),
                ("frm2551Qv2018:registeredName", "SAVE PDF TEST"),
            ],
        );
        STATE.with(|state| *state.borrow_mut() = State::new(folder.path().join("print")));
        STATE.with(|state| {
            state
                .borrow_mut()
                .request("2551Q", "BIR Form 2551Q".to_owned(), input.clone(), "2551Q")
                .expect("preview request");
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let (pdf, _title, dir, _request, _form) =
            runtime.block_on(pdf_bytes_of("2551Q")).expect("PDF bytes");
        let (expected, _, _, _) = native_pdf_for(&input, "2551Q").expect("native_pdf_for");
        assert_eq!(pdf, expected, "pdf_bytes_of must match native_pdf_for");
        let document = lopdf::Document::load_mem(&pdf).expect("PDF parses");
        assert_eq!(
            pdf_info_string(&document, b"BirFormRevision").as_deref(),
            Some("2018")
        );
        assert_eq!(
            pdf_info_string(&document, b"BirEnvelopeSha256").as_deref(),
            Some(input.envelope_hash())
        );
        assert!(
            !dir.exists(),
            "rendering in memory must not create the private handoff folder {}",
            dir.display()
        );
        assert_eq!(write_saved_pdf(None, &pdf).expect("cancel"), None);
        assert!(!dir.exists(), "cancel must not create any folder");

        let target = folder.path().join("chosen.pdf");
        assert_eq!(
            write_saved_pdf(Some(target.clone()), &pdf).expect("write"),
            Some(target.display().to_string())
        );
        let saved = std::fs::read(&target).expect("saved PDF");
        assert_eq!(
            saved, expected,
            "saved file must equal native_pdf_for bytes"
        );
        assert!(
            !dir.exists(),
            "Save as PDF must not create the private handoff folder"
        );
        STATE.with(|state| state.borrow_mut().close_all());
    }

    /// Windows: a PDF that is not one A4 page per sheet is refused, as the macOS capture refuses one.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_refuses_a_pdf_that_is_not_one_a4_page_per_sheet() {
        let not_a4 = captured_page("x");
        assert!(check_a4(&not_a4, 1).is_err(), "a CSS-pixel page is not A4");
        let two = assemble_pdf(&[captured_page("a"), captured_page("b")], CAPTURE_HTML)
            .expect("two A4 pages");
        assert_eq!(check_a4(&two, 2), Ok(()));
        let why = check_a4(&two, 3).expect_err("three sheets, two pages");
        assert!(why.contains("2 pages for 3 sheets"), "{why}");
    }

    /// Windows: the sweep of stale preview folders can tell a running process from a gone one.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_tells_a_running_process_from_a_gone_one() {
        assert!(process_alive(std::process::id()));
        assert!(!process_alive(4_000_001));
    }

    /// Type3 font `ToUnicode` CMap tables read back cleanly through `parse_unicode_map`.
    #[cfg(not(target_os = "macos"))]
    #[test]
    fn a_type3_fonts_unicode_map_is_read() {
        let map = parse_unicode_map(
            "/CIDInit /ProcSet findresource begin 12 dict begin begincmap 1 begincodespacerange <00> <FF> endcodespacerange \
             9 beginbfchar <03> <0020> <37> <0054> <44> <0061> <46> <0063> <48> <0065> <4A> <0067> <4F> <006C> <51> <006E> \
             <55> <0072> endbfchar 3 beginbfrange <33> <35> <0050> <57> <58> <0074> <5B> <5C> <0078> \
             <60> <61> [<0041> <0042>] endbfrange endcmap",
        );
        assert_eq!(map.width, 1);
        let read = |codes: &[u32]| {
            codes
                .iter()
                .filter_map(|c| map.codes.get(c).cloned())
                .collect::<String>()
        };
        assert_eq!(read(&[0x37, 0x48, 0x5B, 0x57]), "Text");
        assert_eq!(read(&[0x33, 0x34, 0x35, 0x03, 0x60, 0x61]), "PQR AB");
    }

    #[test]
    fn a_folio_sheet_prints_on_a4_scaled_down_to_fit() {
        let info = page_info(&html_sheet_doc(&["x"]));
        assert_eq!(info.paper, "A4");
        assert_eq!(info.paper_width, 595.28);
        assert_eq!(info.sheet, "Folio");
        assert_eq!(info.pages, 2);
        assert!(
            (info.zoom - (841.89 - 20.0) / 936.0).abs() < 1e-3,
            "zoom {}",
            info.zoom
        );
    }

    #[test]
    fn a_sheet_that_fits_is_never_scaled_up() {
        let raw = "<html><head><style>@page{size:400pt 500pt}</style></head><body><div class=\"page\"></div></body></html>";
        let info = page_info(&bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html(raw),
        ));
        assert_eq!(
            (
                info.paper.as_str(),
                info.sheet.as_str(),
                info.zoom,
                info.pages
            ),
            ("A4", "Custom", 1.0, 1)
        );
    }

    #[test]
    fn a_document_without_the_paper_style_is_a4_at_scale_one() {
        let info = page_info("<html><body><div class=\"sheet\"></div></body></html>");
        assert_eq!(
            (
                info.paper.as_str(),
                info.sheet.as_str(),
                info.zoom,
                info.pages
            ),
            ("A4", "A4", 1.0, 1)
        );
    }

    #[test]
    fn size_names() {
        assert_eq!(size_name(595.28, 841.89), "A4");
        assert_eq!(size_name(612.0, 936.0), "Folio");
        assert_eq!(size_name(612.0, 792.0), "Letter");
        assert_eq!(size_name(612.0, 1008.0), "Legal");
        assert_eq!(size_name(100.0, 100.0), "Custom");
    }

    #[test]
    fn urls_names_and_stems() {
        assert_eq!(
            url_for(Path::new("/tmp/a b/é.html")),
            "file:///tmp/a%20b/%C3%A9.html"
        );
        assert_eq!(sanitize("2551Q"), "2551Q");
        assert_eq!(sanitize("../x y"), "---x-y");
        assert_eq!(sanitize(""), "preview");
        assert_eq!(
            file_stem("BIR Form 1701Q \u{2014} Juana Santos"),
            "BIR Form 1701Q - Juana Santos"
        );
        assert_eq!(
            file_stem("BIR Form 1701Q – Juana Santos"),
            "BIR Form 1701Q - Juana Santos"
        );
        assert_eq!(
            file_stem("BIR Form 1701Q - Juana Santos"),
            "BIR Form 1701Q - Juana Santos"
        );
        assert_eq!(file_stem("a/b:c"), "a-b-c");
        assert_eq!(file_stem("  "), "Print preview");
    }

    #[test]
    fn the_handoff_assertion_compares_the_exact_final_native_bytes() {
        let folder = tempfile::tempdir().expect("temp");
        let _recorder = host(folder.path());
        let key = key();
        request(
            print_state(8, &[]),
            "BIR Form 2551Q".to_owned(),
            key.clone(),
            "2551Q",
        );
        let (input, _title, dir, form) = snapshot(&key).expect("preview");
        let (expected, _, _, _) = native_pdf_for(&input, &form).expect("native PDF");
        let path = write_pdf(&dir, &form, &expected).expect("handoff");
        let (bytes, sha256) = assert_native_print_handoff(key.clone()).expect("assertion");
        assert_eq!(bytes, expected.len());
        assert_eq!(sha256, sha256_hex(&expected));
        assert_eq!(path, handoff_pdf_path(&dir, &form));

        let mut changed = expected.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        write_private(&path, &changed).expect("mutated handoff");
        let error = assert_native_print_handoff(key.clone()).expect_err("mutated bytes");
        assert!(
            error.contains("handoff bytes differ") && error.contains(&sha256_hex(&expected)),
            "{error}"
        );
        std::fs::remove_file(&path).expect("remove handoff");
        let missing = assert_native_print_handoff(key.clone()).expect_err("missing handoff");
        assert!(missing.contains("Could not read"), "{missing}");
        write_private(&path, &expected).expect("restored handoff");
        forget(&key);
        let stale = assert_native_print_handoff(key).expect_err("closed preview");
        assert!(stale.contains("no longer available"), "{stale}");
    }

    /// Repeated Print presses reuse the one PDF path inside the preview's already random private folder.
    #[test]
    fn repeated_prints_reuse_one_private_pdf_path() {
        let scratch = tempfile::tempdir().unwrap();
        let folder = scratch.path().join("job-2551Q-deadbeefcafebabe");
        let first = write_pdf(&folder, "2551Q", b"%PDF-one").unwrap();
        let second = write_pdf(&folder, "2551Q", b"%PDF-two").unwrap();
        assert_eq!(first, second);
        assert_eq!(first.file_name().unwrap(), "2551Q-deadbeefcafebabe.pdf");
        let pdfs: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.ends_with(".pdf"))
            .collect();
        assert_eq!(pdfs.len(), 1, "{pdfs:?}");
        assert_eq!(std::fs::read(&second).unwrap(), b"%PDF-two");
    }

    #[test]
    fn windows_paths_become_file_urls_webview2_loads() {
        let owner = concat!("x", "");
        let short_owner = concat!("ADMINI", "~1");
        assert_eq!(
            file_url(
                &format!(r"C:\Users\{owner}\AppData\Local\Temp\ebirforms-print-1\2551Q\sheet.html"),
                true
            ),
            format!(
                "file:///C:/Users/{owner}/AppData/Local/Temp/ebirforms-print-1/2551Q/sheet.html"
            )
        );
        assert_eq!(
            file_url(&format!(r"C:\Users\{short_owner}\a b\é.html"), true),
            format!("file:///C:/Users/{short_owner}/a%20b/%C3%A9.html")
        );
        assert_eq!(
            file_url(r"\\?\D:\x\sheet.html", true),
            "file:///D:/x/sheet.html"
        );
        assert_eq!(
            file_url(r"\\server\share\x\sheet.html", true),
            "file://server/share/x/sheet.html"
        );
        assert_eq!(
            file_url(r"\\?\UNC\server\share\sheet.html", true),
            "file://server/share/sheet.html"
        );
        assert_eq!(file_url(r"/tmp/a\b.html", false), "file:///tmp/a%5Cb.html");
        assert_eq!(
            file_url("/tmp/a b/é.html", false),
            "file:///tmp/a%20b/%C3%A9.html"
        );
    }

    /// The folder previews are written to, as this system names it, is a URL with nothing of the path encoded but
    /// what a URL needs.
    #[cfg(windows)]
    #[test]
    fn the_preview_folder_is_a_loadable_file_url_here() {
        let url = url_for(
            &std::env::temp_dir()
                .join("ebirforms-print-1")
                .join("sheet.html"),
        );
        assert!(
            url.starts_with("file:///") && url.as_bytes().get(9) == Some(&b':'),
            "{url}"
        );
        assert!(!url.contains("%5C") && !url.contains("%3A"), "{url}");
    }

    #[test]
    fn the_folders_of_gone_processes_are_swept_and_nothing_else() {
        let parent = tempfile::tempdir().unwrap();
        let make = |name: &str| {
            let folder = parent.path().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("sheet.html"), "x").unwrap();
            folder
        };
        let gone = make("ebirforms-print-4000001");
        let running = make("ebirforms-print-4000002");
        let mine = make(&format!("ebirforms-print-{}", std::process::id()));
        let other = make("ebirforms-print-notapid");
        let unrelated = make("something-else");
        sweep_stale(parent.path(), |pid| pid == 4_000_002);
        assert!(!gone.exists(), "a gone process's folder is deleted");
        assert!(running.exists() && mine.exists() && other.exists() && unrelated.exists());
        assert!(process_alive(std::process::id()));
        sweep_stale(Path::new("/no/such/folder"), |_| false);
    }

    #[cfg(unix)]
    fn mode_of(path: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    #[cfg(unix)]
    #[test]
    fn the_folders_and_files_of_a_preview_are_this_users_only() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("ebirforms-print-1");
        let mut state = State::new(root.clone());
        state
            .request(
                "2551Q",
                "BIR Form 2551Q — Juana".to_owned(),
                print_state(1, &[("planted", "Juana")]),
                "2551Q",
            )
            .unwrap();
        assert!(
            !root.exists(),
            "a structured preview request itself writes no artifact"
        );
        let preview_dir = state.previews["2551Q"].dir.clone();
        private_dir(&preview_dir).unwrap();
        assert_eq!(mode_of(&root), 0o700, "the folder of the run");
        assert_eq!(mode_of(&preview_dir), 0o700, "the folder of the preview");
        let sheet = preview_dir.join("materialized-sheet.html");
        write_private(&sheet, b"sheet").unwrap();
        assert_eq!(mode_of(&sheet), 0o600, "a materialized sheet");
        write_private(&sheet, b"replaced").unwrap();
        assert_eq!(mode_of(&sheet), 0o600, "the sheet rewritten by an edit");
        let pdf = write_pdf(&preview_dir, "2551Q", b"%PDF-1.4").unwrap();
        let pdf_name = pdf.file_name().unwrap().to_string_lossy();
        assert!(
            pdf_name.starts_with("2551Q-") && pdf_name.ends_with(".pdf"),
            "{pdf_name}"
        );
        assert!(pdf.parent() == Some(preview_dir.as_path()));
        assert_eq!(mode_of(&pdf), 0o600, "the PDF Print writes");
        let open = folder.path().join("open");
        std::fs::create_dir(&open).unwrap();
        std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        private_dir(&open).unwrap();
        assert_eq!(mode_of(&open), 0o700);
        let link = folder.path().join("link");
        std::os::unix::fs::symlink(&open, &link).unwrap();
        assert!(
            private_dir(&link).is_err(),
            "a link at the folder's name is not followed"
        );
    }

    #[test]
    fn preview_and_pdf_file_names_use_the_form_and_a_random_id_never_the_taxpayer() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("previews").join("print");
        let mut state = State::new(root.clone());
        state
            .request(
                "draft-1",
                "BIR Form 2551Q — Juana Santos".to_owned(),
                print_state(1, &[("planted", "Juana Santos")]),
                "2551Q",
            )
            .unwrap();
        let preview_dir = state.previews["draft-1"].dir.clone();
        let dir_name = preview_dir.file_name().unwrap().to_string_lossy();
        assert!(dir_name.starts_with("job-2551Q-"), "{dir_name}");
        assert_ne!(dir_name, "2551Q");
        assert!(!dir_name.contains("Juana"), "{dir_name}");
        assert!(!dir_name.contains("Santos"), "{dir_name}");
        assert!(
            !preview_dir.exists(),
            "the structured input does not materialize a sheet at preview-open time"
        );

        private_dir(&preview_dir).unwrap();
        let pdf = write_pdf(&preview_dir, "2551Q", b"%PDF-1.4").unwrap();
        let pdf_name = pdf.file_name().unwrap().to_string_lossy();
        assert!(pdf_name.starts_with("2551Q-"), "{pdf_name}");
        assert!(pdf_name.ends_with(".pdf"), "{pdf_name}");
        assert!(!pdf_name.contains("Juana"), "{pdf_name}");
        assert!(!pdf_name.contains("Santos"), "{pdf_name}");
        assert_eq!(
            print_job_name("2551Q"),
            "2551Q",
            "the OS print job name carries no taxpayer text or TIN"
        );
    }

    /// A listener that starts before the door names a scratch database still chooses that
    /// database's private previews folder when the first structured preview is requested.
    /// The artifact itself is materialized only for output.
    #[test]
    fn the_live_preview_root_is_chosen_when_the_first_artifact_is_written() {
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        bir_core::db::capture_database_path_override().run(|| {
            bir_core::db::set_database_path_override(Some(database));
            let mut state = State::new(PathBuf::new());
            state
                .request("2551Q", "t".to_owned(), print_state(1, &[]), "2551Q")
                .unwrap();
            let expected = scratch.path().join("room").join("previews").join("print");
            assert!(
                state.root.starts_with(&expected),
                "{:?} is not under {expected:?}",
                state.root
            );
            assert!(
                !expected.exists(),
                "a structured preview request itself writes no artifact"
            );
            let artifact = state.previews["2551Q"].dir.clone();
            private_dir(&artifact).unwrap();
            write_private(&artifact.join("print.pdf"), b"pdf").unwrap();
            assert!(expected.exists());
            state.close_all();
        });
    }

    #[test]
    fn quitting_deletes_every_preview_folder() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("root");
        let mut state = State::new(root.clone());
        state
            .request("2551Q", "t".to_owned(), print_state(1, &[]), "2551Q")
            .unwrap();
        state
            .request("1601C", "t".to_owned(), print_state(2, &[]), "2551Q")
            .unwrap();
        let pdf_dir = state.previews["1601C"].dir.clone();
        write_pdf(&pdf_dir, "1601C", b"%PDF").unwrap();
        state.close_all();
        assert!(
            !root.exists(),
            "the run's folder, every preview and PDF in it"
        );
        assert!(state.previews.is_empty());

        let folder = tempfile::tempdir().unwrap();
        let _recorder = host(folder.path());
        let key = key();
        request(print_state(1, &[]), "t".to_owned(), key.clone(), "2551Q");
        let artifact = STATE.with(|state| state.borrow().previews[&key].dir.clone());
        private_dir(&artifact).unwrap();
        write_private(&artifact.join("print.pdf"), b"pdf").unwrap();
        remove_all();
        assert!(!has_live(&key));
        assert!(!folder.path().exists(), "the thread's folder is gone");
    }

    #[test]
    fn closing_deletes_the_files() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("root");
        let mut state = State::new(root.clone());
        state
            .request("2551Q", "t".to_owned(), print_state(1, &[]), "2551Q")
            .unwrap();
        state
            .request("1601C", "t".to_owned(), print_state(2, &[]), "2551Q")
            .unwrap();
        let first_dir = state.previews["2551Q"].dir.clone();
        let second_dir = state.previews["1601C"].dir.clone();
        private_dir(&first_dir).unwrap();
        private_dir(&second_dir).unwrap();
        state.close("2551Q");
        assert!(!first_dir.exists() && second_dir.exists());
        state.close("1601C");
        assert!(!root.exists(), "the last one takes the folder");
        state.close("1601C");
    }

    #[test]
    fn a_pdf_in_flight_never_survives_a_session_change_or_same_form_replacement() {
        for session_change in [false, true] {
            let folder = tempfile::tempdir().unwrap();
            STATE.with(|state| {
                *state.borrow_mut() = State::new(folder.path().to_path_buf());
                state
                    .borrow_mut()
                    .request(
                        "2551Q",
                        "Old taxpayer".into(),
                        print_state(1, &[("planted", "old")]),
                        "2551Q",
                    )
                    .unwrap();
            });
            futures::executor::block_on(async {
                let (send, receive) = futures::channel::oneshot::channel();
                let mut pending = Box::pin(pdf_with("2551Q", |input, _form| async move {
                    assert_eq!(input.slug(), "2551q-2018");
                    receive.await.unwrap();
                    Ok(vec![1, 2, 3])
                }));
                assert!(futures::poll!(pending.as_mut()).is_pending());
                let old = STATE.with(|state| state.borrow().previews["2551Q"].request.clone());
                STATE.with(|state| {
                    let mut state = state.borrow_mut();
                    if session_change {
                        state.close_all();
                    }
                    state
                        .request(
                            "2551Q",
                            "New taxpayer".into(),
                            print_state(2, &[("planted", "new")]),
                            "2551Q",
                        )
                        .unwrap();
                    assert_ne!(old.id, state.previews["2551Q"].request.id);
                });
                send.send(()).unwrap();
                assert!(
                    pending
                        .await
                        .unwrap_err()
                        .contains("closed or was replaced")
                );
                assert!(
                    !old.is_live(),
                    "a queued main-thread presentation also refuses the old request"
                );
                let (pdf, title, _, current, form) =
                    pdf_with("2551Q", |_input, _form| async { Ok(vec![4]) })
                        .await
                        .unwrap();
                assert_eq!(pdf, vec![4]);
                assert_eq!(title, "New taxpayer");
                assert_eq!(form, "2551Q");
                assert!(current.is_live());
                STATE.with(|state| state.borrow_mut().close_all());
                assert!(
                    current.check().is_err(),
                    "revocation after PDF completion still prevents presentation"
                );
            });
        }
    }

    #[test]
    fn missing_previews_and_failed_pdf_generation_do_not_produce_a_document() {
        let folder = tempfile::tempdir().unwrap();
        STATE.with(|state| *state.borrow_mut() = State::new(folder.path().to_path_buf()));
        futures::executor::block_on(async {
            assert!(
                pdf_with("2551Q", |_, _| async {
                    panic!("a missing preview must not be rendered")
                })
                .await
                .is_err()
            );
            STATE.with(|state| {
                state
                    .borrow_mut()
                    .request("2551Q", "t".into(), print_state(1, &[]), "2551Q")
                    .unwrap();
            });
            assert_eq!(
                pdf_with("2551Q", |_, _| async { Err("PDF failed".into()) })
                    .await
                    .unwrap_err(),
                "PDF failed"
            );
            STATE.with(|state| state.borrow_mut().close_all());
        });
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_hooks_open_one_preview_and_follow_edits() {
        let folder = tempfile::tempdir().unwrap();
        let recorder = host(folder.path());
        let key = key();
        assert!(!has_live(&key));
        request(
            print_state(1, &[("planted", "a")]),
            "BIR Form".to_owned(),
            key.clone(),
            "2551Q",
        );
        assert!(has_live(&key));
        assert_eq!(kinds(&recorder), vec![PrintEventKind::Open]);

        live_update(
            &key,
            print_state(2, &[("planted", "typed")]),
            Instant::now(),
        );
        assert_eq!(
            kinds(&recorder),
            vec![PrintEventKind::Open, PrintEventKind::Update]
        );
        assert_eq!(recorder.events.borrow()[1].revision, 2);

        live_update("other", print_state(3, &[("planted", "x")]), Instant::now());
        assert_eq!(recorder.events.borrow().len(), 2);

        request(
            print_state(4, &[("planted", "b")]),
            "BIR Form".to_owned(),
            key.clone(),
            "2551Q",
        );
        assert_eq!(
            kinds(&recorder),
            vec![
                PrintEventKind::Open,
                PrintEventKind::Update,
                PrintEventKind::Open,
                PrintEventKind::Update,
            ]
        );

        forget(&key);
        assert!(!has_live(&key));
    }

    #[test]
    fn a_fill_is_not_made_for_a_form_with_no_window() {
        let folder = tempfile::tempdir().unwrap();
        let recorder = host(folder.path());
        live_update(
            "nobody",
            print_state(1, &[("planted", "x")]),
            Instant::now(),
        );
        assert!(recorder.events.borrow().is_empty());
    }

    #[test]
    fn without_a_host_nothing_counts_as_open() {
        let folder = tempfile::tempdir().unwrap();
        let key = key();
        STATE.with(|state| {
            let mut state = state.borrow_mut();
            state.root = folder.path().to_path_buf();
            state.backend = None;
        });
        request(print_state(1, &[]), "t".to_owned(), key.clone(), "2551Q");
        assert!(!has_live(&key));
        live_update(&key, print_state(2, &[("planted", "x")]), Instant::now());
        let recorder = host(folder.path());
        request(print_state(3, &[]), "t".to_owned(), key.clone(), "2551Q");
        assert_eq!(has_live(&key), !cfg!(target_os = "android"));
        let id = STATE.with(|state| state.borrow().backend.as_ref().unwrap().0);
        uninstall(id);
        assert!(!has_live(&key));
        assert_eq!(kinds(&recorder).len(), 1);
        STATE.with(|state| state.borrow_mut().close(&key));
    }

    #[test]
    fn a_newer_host_is_not_stopped_by_an_older_stop() {
        let folder = tempfile::tempdir().unwrap();
        let _first = host(folder.path());
        let older = STATE.with(|state| state.borrow().backend.as_ref().unwrap().0);
        let _second = host(folder.path());
        uninstall(older);
        assert!(backend().is_some());
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_hooks_of_the_app_reach_this_module() {
        use bir_app_api::hooks::Hooks;
        let folder = tempfile::tempdir().unwrap();
        let recorder = host(folder.path());
        let hooks = crate::hooks::NshHooks;
        let key = key();
        hooks.print_preview_request(
            print_state(1, &[("planted", "a")]),
            "t".to_owned(),
            key.clone(),
            "2551Q",
        );
        assert!(hooks.print_preview_has_live(&key));
        hooks.print_preview_live_update(&key, print_state(2, &[("planted", "z")]), Instant::now());
        assert_eq!(
            kinds(&recorder),
            vec![PrintEventKind::Open, PrintEventKind::Update]
        );
        forget(&key);
        assert!(!hooks.print_preview_has_live(&key));
    }

    /// Windows pins the preview as its save panel's owner.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn the_save_panel_owner_is_the_preview_window() {
        use windows_print::WindowRecord;
        let main = crate::os_login::APP_WINDOW_TITLE;
        let preview =
            || WindowRecord::for_test(44, 7, "NshWindow", true, false, "BIR Form 2551Q · Q4 2026");
        let chrome = WindowRecord::for_test(10, 8, "Chrome_WidgetWin_1", true, false, "");
        let app_main = WindowRecord::for_test(11, 7, "NshWindow", true, false, main);
        assert_eq!(
            windows_print::pick_preview_owner(
                Some(&chrome),
                &[app_main.clone(), preview()],
                7,
                "2551Q",
                main
            ),
            Some(44)
        );
        assert_eq!(
            windows_print::pick_preview_owner(Some(&preview()), &[], 7, "2551Q", main),
            Some(44),
            "the foreground preview wins"
        );
        assert_eq!(
            windows_print::pick_preview_owner(Some(&chrome), &[app_main], 7, "2551Q", main),
            None,
            "the main window is never the owner"
        );
    }

    #[test]
    fn a_save_path_is_only_honoured_in_a_test_environment() {
        assert_eq!(
            save_target(true, Some("/tmp/x.pdf")),
            Some(PathBuf::from("/tmp/x.pdf"))
        );
        assert_eq!(
            save_target(false, Some("/tmp/x.pdf")),
            None,
            "outside a test the person is asked"
        );
        assert_eq!(save_target(true, Some("")), None);
        assert_eq!(save_target(true, None), None);
        let absolute = if cfg!(windows) {
            r"C:\tmp\e2e-proof.pdf"
        } else {
            "/tmp/e2e-proof.pdf"
        };
        assert_eq!(
            save_target_choice(true, None, Some(absolute)),
            Some(PathBuf::from(absolute))
        );
        assert_eq!(
            save_target_choice(true, Some("/tmp/explicit.pdf"), Some(absolute)),
            Some(PathBuf::from("/tmp/explicit.pdf")),
            "the fixture's explicit path wins"
        );
        assert_eq!(save_target_choice(false, None, Some(absolute)), None);
        assert_eq!(save_target_choice(true, None, Some("relative.pdf")), None);
        assert_eq!(
            with_pdf_extension(PathBuf::from("/a/b")),
            PathBuf::from("/a/b.pdf")
        );
        assert_eq!(
            with_pdf_extension(PathBuf::from("/a/b.PDF")),
            PathBuf::from("/a/b.PDF")
        );
    }

    #[test]
    fn the_capture_style_goes_last_in_the_head() {
        let doc = for_capture("<html><head><style>a{}</style></head><body></body></html>");
        assert!(doc.find("pdf-capture").unwrap() > doc.find("a{}").unwrap());
        assert!(doc.find("pdf-capture").unwrap() < doc.find("</head>").unwrap());
        assert!(for_capture("<p>x</p>").starts_with("<style id=\"pdf-capture\">"));
    }

    /// A minimal print document identity for capture-merge tests.
    const CAPTURE_HTML: &str = "<html data-revision=\"2018\"></html>";

    /// What WebKit's createPDF gives for one sheet: a single page of 794 x 1123 whole CSS pixels.
    fn captured_page(content: &str) -> Vec<u8> {
        use lopdf::{Document, Object, Stream, dictionary};
        let mut document = Document::with_version("1.7");
        let pages = document.new_object_id();
        let font = document.add_object(
            dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" },
        );
        let contents =
            document.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
        let page = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages,
            "MediaBox" => vec![0.into(), 0.into(), 794.into(), 1123.into()],
            "Contents" => contents,
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        });
        document.objects.insert(
            pages,
            Object::Dictionary(
                dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
            ),
        );
        let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        document.trailer.set("Root", catalog);
        let mut out = Vec::new();
        document.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn one_capture_per_sheet_becomes_one_a4_page_each() {
        let pages: Vec<Vec<u8>> = ["Juana Santos", "TIN 000-123-453", "Page three"]
            .iter()
            .map(|text| captured_page(&format!("BT /F1 18 Tf 72 700 Td ({text}) Tj ET")))
            .collect();
        let pdf = assemble_pdf(&pages, CAPTURE_HTML).expect("assembled");
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sheet.pdf");
        std::fs::write(&path, &pdf).unwrap();
        let probe = probe_pdf(&path).unwrap();
        assert_eq!(probe.pages, 3, "a page per sheet");
        assert!(
            (probe.width_pt - f64::from(PAPER_WIDTH_PT)).abs() < 0.01
                && (probe.height_pt - f64::from(PAPER_HEIGHT_PT)).abs() < 0.01,
            "{probe:?}"
        );
        assert!(probe.content_bytes > 0 && probe.bytes as usize == pdf.len());
        #[cfg(target_os = "macos")]
        assert!(
            probe.text.contains("Juana Santos") && probe.text.contains("Page three"),
            "text: {:?}",
            probe.text
        );
    }

    /// What the system print panel is asked for: PDFKit's operation for the PDF, A4 with no margins, with the panel.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_print_operation_is_a4_with_no_margins_and_the_panel() {
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::{AnyObject, Bool};
        use objc2_foundation::NSSize;
        let pdf = assemble_pdf(
            &[captured_page("BT /F1 18 Tf 72 700 Td (Page) Tj ET")],
            CAPTURE_HTML,
        )
        .expect("assembled");
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sheet.pdf");
        std::fs::write(&path, pdf).unwrap();
        let operation =
            mac::print_operation(&path.display().to_string(), "2551Q").expect("an operation");
        // SAFETY: reading the operation's settings; nothing is shown.
        unsafe {
            let info: Retained<AnyObject> = msg_send![&operation, printInfo];
            let paper: NSSize = msg_send![&info, paperSize];
            let (top, left): (f64, f64) =
                (msg_send![&info, topMargin], msg_send![&info, leftMargin]);
            let panel: Bool = msg_send![&operation, showsPrintPanel];
            assert!(
                (paper.width - 595.28).abs() < 1.0 && (paper.height - 841.89).abs() < 1.0,
                "paper {paper:?}"
            );
            assert_eq!((top, left), (0.0, 0.0));
            assert!(panel.as_bool());
        }
        assert!(mac::print_operation("/no/such/file.pdf", "2551Q").is_err());
    }

    #[test]
    fn a_capture_that_is_not_one_a4_sheet_is_refused() {
        assert!(assemble_pdf(&[], CAPTURE_HTML).is_err());
        assert!(assemble_pdf(&[b"not a pdf".to_vec()], CAPTURE_HTML).is_err());
    }

    #[test]
    fn a_blank_pdf_is_seen_as_blank() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("blank.pdf");
        std::fs::write(&path, captured_page("")).unwrap();
        let probe = probe_pdf(&path).unwrap();
        assert_eq!((probe.pages, probe.content_bytes), (1, 0));
        assert!(probe_pdf(&folder.path().join("missing.pdf")).is_err());
        std::fs::write(folder.path().join("junk.pdf"), "junk").unwrap();
        assert!(probe_pdf(&folder.path().join("junk.pdf")).is_err());
    }

    #[test]
    fn a_failed_print_or_save_is_written_to_the_log_and_a_cancel_is_not() {
        let folder = tempfile::tempdir().unwrap();

        let options = bir_core::logging::InstallOptions {
            stdout: false,
            developer_mode: false,
            default_filter: "nsh_app_ebirforms=info,bir_app_api=info,bir_core=info,panic=error",
        };
        bir_core::test_env::with_vars_scoped(
            [
                ("BIR_LOG_DIR", Some(folder.path().as_os_str())),
                ("RUST_LOG", None),
            ],
            || {
                bir_core::logging::with_thread_subscriber(options, || {
                    let failed: Result<(), String> =
                        logged("Print", Err("The printer Office is not available.".into()));
                    assert_eq!(
                        failed,
                        Err("The printer Office is not available.".to_owned())
                    );
                    let cancelled: Result<Option<String>, String> = logged("Save as PDF", Ok(None));
                    assert_eq!(cancelled, Ok(None));
                    let saved = logged("Save as PDF", Ok(Some("C:/x.pdf".to_owned())));
                    assert_eq!(saved, Ok(Some("C:/x.pdf".to_owned())));
                    let _: Result<Option<String>, String> = logged(
                        "Save as PDF",
                        Err("The save panel could not open: no owner window".into()),
                    );
                    Print::stopped_waiting("Save as PDF".to_owned());
                });
            },
        );
        let log: String = std::fs::read_dir(folder.path())
            .unwrap()
            .filter_map(|entry| std::fs::read_to_string(entry.ok()?.path()).ok())
            .collect();
        let line = |needle: &str| {
            log.lines()
                .find(|line| line.contains(needle))
                .unwrap_or_else(|| panic!("{needle:?} not in {log}"))
        };
        assert!(line("Print failed: The printer Office is not available.").contains("WARN"));
        assert!(
            line("Save as PDF failed: The save panel could not open: no owner window")
                .contains("WARN")
        );
        assert!(line("Save as PDF: the person stopped waiting for it to finish").contains("WARN"));
        assert_eq!(log.matches(" failed: ").count(), 2, "{log}");
    }

    #[test]
    fn a_preview_request_carries_a_render_key_and_writes_no_sheet_file() {
        let folder = tempfile::tempdir().expect("temp");
        let root = folder.path().join("print");
        let mut state = State::new(root.clone());
        let input = print_state(1, &[("planted", "TIN 123-456-789")]);
        let render_key = input.render_key();
        let events = state
            .request("draft-1", "BIR Form 2551Q".to_owned(), input, "2551Q")
            .expect("request");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, PrintEventKind::Open);
        assert_eq!(events[0].render_key, render_key);
        assert_eq!(events[0].revision, 1);
        assert!(events[0].pages > 0);
        assert!(
            !root.exists(),
            "the preview request itself wrote a print artifact folder"
        );
        let shown = format!("{:?}", events[0]);
        assert!(!shown.contains("123-456-789"), "{shown}");
    }

    #[test]
    fn an_update_uses_the_structured_input_revision_and_equal_input_is_not_sent() {
        let folder = tempfile::tempdir().expect("temp");
        let mut state = State::new(folder.path().join("print"));
        let input = print_state(1, &[]);
        state
            .request(
                "draft-1",
                "BIR Form 2551Q".to_owned(),
                input.clone(),
                "2551Q",
            )
            .expect("request");
        assert!(state.update("draft-1", input).is_empty());
        let same_input_new_revision = print_state(2, &[]);
        assert!(
            state.update("draft-1", same_input_new_revision).is_empty(),
            "an unchanged input is not repainted only because its revision moved"
        );

        let newer = print_state(3, &[("planted", "changed")]);
        let events = state.update("draft-1", newer);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, PrintEventKind::Update);
        assert_eq!(events[0].revision, 3);
    }

    #[test]
    fn every_interactive_hit_box_has_a_writer_key_on_all_44_sheets() {
        for slug in bir_sheet::embedded_slugs() {
            let input =
                PrintState::new(slug, 1, BTreeMap::new(), None, false).expect("print state");
            let filled = filled_sheet_for(&input).expect("filled sheet");
            let mut expected = Vec::new();
            for paper in &filled.papers {
                for page in &paper.pages {
                    expected.extend(
                        page.cells
                            .iter()
                            .filter(|cell| cell.cell.fillable() && !cell.cell.writer_key.is_empty())
                            .map(|cell| (cell.cell.id.clone(), cell.cell.writer_key.clone())),
                    );
                }
                for strip in &paper.strips {
                    expected.extend(
                        strip
                            .cells
                            .iter()
                            .filter(|cell| cell.cell.fillable() && !cell.cell.writer_key.is_empty())
                            .map(|cell| (cell.cell.id.clone(), cell.cell.writer_key.clone())),
                    );
                }
            }
            expected.sort();

            let document = sheet_ops_document_for(&input, slug).expect("canvas operations");
            let mut actual = document
                .pages
                .iter()
                .flat_map(|page| &page.cells)
                .map(|cell| (cell.id.clone(), cell.writer_key.clone()))
                .collect::<Vec<_>>();
            actual.sort();

            assert!(
                actual.iter().all(|(_, writer_key)| !writer_key.is_empty()),
                "{slug}: an interactive hit box has an empty writer key"
            );
            assert_eq!(actual, expected, "{slug}: interactive hit boxes");
            if slug == "1702rt-2018c" {
                assert!(
                    actual.iter().any(|(id, writer_key)| {
                        id == "p1c12" && writer_key == "frm1702RT:rdoPg1I3AmmendYes"
                    }),
                    "1702RT amended-yes carries its writer key"
                );
            }
        }
        assert_eq!(bir_sheet::embedded_slugs().len(), 44);
    }

    #[test]
    fn an_older_revision_cannot_move_a_preview_backwards() {
        let folder = tempfile::tempdir().expect("temp");
        let mut state = State::new(folder.path().join("print"));
        let writer_key = "frm2551q:txtTaxpayerName";
        state
            .request(
                "draft-1",
                "BIR Form 2551Q".to_owned(),
                print_state(2, &[(writer_key, "NEWER VALUE")]),
                "2551Q",
            )
            .expect("newer request");

        let stale = print_state(1, &[(writer_key, "OLDER VALUE")]);
        assert!(
            state
                .request(
                    "draft-1",
                    "BIR Form 2551Q".to_owned(),
                    stale.clone(),
                    "2551Q",
                )
                .expect("stale request is ignored")
                .is_empty()
        );
        assert!(state.update("draft-1", stale).is_empty());
        let held = &state.previews["draft-1"].state;
        assert_eq!(held.revision(), 2);
        assert_eq!(
            held.print_map().get(writer_key).map(String::as_str),
            Some("NEWER VALUE")
        );

        let same = print_state(2, &[(writer_key, "NEWER VALUE")]);
        assert!(
            state
                .request("draft-1", "BIR Form 2551Q".to_owned(), same, "2551Q",)
                .expect("equal input is a no-op")
                .is_empty()
        );
    }

    #[test]
    fn a_second_request_reloads_changed_text_in_the_canvas_operations() {
        let folder = tempfile::tempdir().expect("temp");
        let mut state = State::new(folder.path().join("print"));
        let writer_key = "frm1601c:txtTaxpayerName";
        let first = PrintState::new(
            "1601c-2018",
            1,
            BTreeMap::from([(writer_key.to_owned(), "FIRST NAME".to_owned())]),
            None,
            false,
        )
        .expect("first print state");
        state
            .request("draft-1", "BIR Form 1601C".to_owned(), first, "1601C")
            .expect("first request");
        let second = PrintState::new(
            "1601c-2018",
            2,
            BTreeMap::from([(writer_key.to_owned(), "SECOND NAME".to_owned())]),
            None,
            false,
        )
        .expect("second print state");
        let events = state
            .request("draft-1", "BIR Form 1601C".to_owned(), second, "1601C")
            .expect("second request");
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, PrintEventKind::Open);
        assert_eq!(events[1].kind, PrintEventKind::Update);
        assert_eq!(events[0].revision, 2);
        assert_eq!(events[1].revision, 2);
        assert_eq!(events[0].request_id, events[1].request_id);

        let input = state.previews["draft-1"].state.clone();
        let document = sheet_ops_document_for(&input, "1601C").expect("canvas operations");
        let condensed_pages: Vec<String> = document
            .pages
            .iter()
            .map(|page| {
                page.ops
                    .iter()
                    .map(|op| op.text.as_str())
                    .collect::<String>()
                    .chars()
                    .filter(|character| !character.is_whitespace())
                    .collect()
            })
            .collect();
        assert!(
            condensed_pages
                .iter()
                .any(|text| text.contains("SECONDNAME")),
            "the new revision's text is visible in the canvas data"
        );
        assert!(
            !condensed_pages
                .iter()
                .any(|text| text.contains("FIRSTNAME")),
            "the old revision's text is not still visible"
        );
    }

    #[test]
    fn closing_removes_only_the_preview_artifact_folder() {
        let folder = tempfile::tempdir().expect("temp");
        let root = folder.path().join("print");
        let mut state = State::new(root.clone());
        state
            .request(
                "draft-1",
                "BIR Form 2551Q".to_owned(),
                print_state(1, &[]),
                "2551Q",
            )
            .expect("request");
        let artifact = state.previews["draft-1"].dir.clone();
        std::fs::create_dir_all(&artifact).expect("artifact folder");
        std::fs::write(artifact.join("print.pdf"), b"pdf").expect("artifact");
        state.close("draft-1");
        assert!(!artifact.exists());
    }

    #[test]
    fn sheet_ops_debug_masks_field_text() {
        let op = SheetOp {
            kind: "text".to_owned(),
            text: "TIN 123-456-789".to_owned(),
            ..SheetOp::default()
        };
        let op_debug = format!("{op:?}");
        assert!(!op_debug.contains("123-456-789"), "{op_debug}");
        assert!(op_debug.contains("<redacted>"), "{op_debug}");
        let page = SheetOpsPage {
            label: "Page".to_owned(),
            width: 1.0,
            height: 1.0,
            ops: vec![op],
            cells: Vec::new(),
        };
        let document = SheetOpsDocument {
            pages: vec![page],
            form: "2551Q".to_owned(),
        };
        let shown = format!("{document:?}");
        assert!(!shown.contains("123-456-789"), "{shown}");
    }

    /// Every committed sample's print input: the 44 blank sheets and the filled print inputs,
    /// as (name, print state).
    fn committed_sample_states() -> Vec<(String, PrintState)> {
        let mut states = Vec::new();
        for slug in bir_sheet::embedded_slugs() {
            let input =
                PrintState::new(slug, 1, BTreeMap::new(), None, false).expect("blank print state");
            states.push((format!("blank {slug}"), input));
        }
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../crates/bir-app-api/tests/v2-print-input");
        let mut files = std::fs::read_dir(&folder)
            .expect("the filled print inputs")
            .map(|entry| entry.expect("entry").path())
            .filter(|path| path.to_string_lossy().ends_with(".print-input.json"))
            .collect::<Vec<_>>();
        files.sort();
        for path in files {
            let sample: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&path).expect("read")).expect("json");
            let fields = sample["print_map_fields"]
                .as_object()
                .expect("print_map_fields")
                .iter()
                .map(|(key, value)| {
                    let value = value
                        .as_str()
                        .unwrap_or_else(|| panic!("{key} is a string"));
                    (key.clone(), value.to_owned())
                })
                .collect::<BTreeMap<_, _>>();
            // As the print gates read them: the print map alone, no receipt page, not a test send.
            let input = PrintState::new(
                sample["slug"].as_str().expect("slug"),
                1,
                fields,
                None,
                false,
            )
            .expect("filled print state");
            states.push((sample["stem"].as_str().expect("stem").to_owned(), input));
        }
        states
    }

    #[test]
    fn every_committed_sample_builds_its_canvas_operations() {
        let states = committed_sample_states();
        assert_eq!(
            states.len(),
            44 + 80,
            "the 44 blank sheets and the 80 filled inputs"
        );
        let mut failed = Vec::new();
        let mut clipped = Vec::new();
        for (name, input) in &states {
            let filled = filled_sheet_for(input).expect("filled sheet");
            let pages = bir_sheet::layout(&filled).expect("laid-out pages");
            if pages
                .iter()
                .any(|page| page.ops.iter().any(|op| matches!(op, bir_sheet::Op::Clip(_))))
            {
                clipped.push(name.clone());
            }
            match sheet_ops_document_from(&filled, &pages, "TEST") {
                Ok(document) => {
                    assert_eq!(
                        document.pages.len(),
                        pages.len(),
                        "{name}: the preview shows every printed page"
                    );
                    for (page, ops) in document.pages.iter().zip(&pages) {
                        assert_eq!(page.ops.len(), ops.ops.len(), "{name}: no operation is dropped");
                    }
                }
                Err(error) => failed.push(format!("{name}: {error}")),
            }
        }
        assert!(
            failed.is_empty(),
            "{} of {} samples cannot be drawn by the preview:\n{}",
            failed.len(),
            states.len(),
            failed.join("\n")
        );
        assert!(
            clipped.is_empty(),
            "every value of a sample prints on the form's own pages: {clipped:?}"
        );
    }

    /// A letter's or a receipt's facts, its body `lines` numbered lines long.
    fn mail_of(lines: usize) -> bir_sheet::ReceiptPage {
        bir_sheet::ReceiptPage {
            subject: "Tax Return Receipt Confirmation".to_owned(),
            from: "sender@example.test".to_owned(),
            to: "filer@example.test".to_owned(),
            received_at: "18 December 2026, 10:30 AM".to_owned(),
            body_text: (1..=lines)
                .map(|line| format!("Letter line {line}."))
                .collect::<Vec<_>>()
                .join("\n"),
            ..bir_sheet::ReceiptPage::default()
        }
    }

    /// A BIR letter opened by itself, as Filings, a filed original and Mail ask for it.
    fn letter(lines: usize) -> PrintState {
        PrintState::new(
            bir_sheet::CONFIRMATION_SLUG,
            1,
            BTreeMap::new(),
            Some(mail_of(lines)),
            false,
        )
        .expect("a letter")
    }

    #[test]
    fn a_letter_by_itself_has_its_page_info_and_its_page() {
        let info = page_info_for_state(&letter(3)).expect("page info");
        assert_eq!((info.pages, info.paper.as_str()), (1, "A4"));
        assert_eq!(info.sheet, "A4", "the letter is as large as its paper");
        assert!((info.paper_width - 595.28).abs() < 0.01);
        assert!(info.zoom > 0.9 && info.zoom < 1.0, "{}", info.zoom);
    }

    /// Every kind of print the app asks for: what the window says, what it draws and what Print and
    /// Save as PDF make have the same pages, and the last line of its mail stands on the last one.
    #[test]
    fn every_kind_of_print_opens_and_makes_the_same_pages() {
        let form = |receipt, test_send| {
            PrintState::new("2551q-2018", 1, BTreeMap::new(), receipt, test_send).expect("a form")
        };
        let own = native_pages_for(&form(None, false)).expect("a form").len();
        let kinds = [
            ("a form", "2551Q", form(None, false), own, None),
            (
                "a form with its receipt",
                "2551Q",
                form(Some(mail_of(3)), false),
                own + 1,
                Some(3),
            ),
            (
                "a form with a long receipt",
                "2551Q",
                form(Some(mail_of(90)), false),
                own + 2,
                Some(90),
            ),
            ("a test send", "2551Q", form(None, true), own, None),
            ("a letter", "confirmation", letter(3), 1, Some(3)),
            (
                "a letter of two pages",
                "confirmation",
                letter(90),
                2,
                Some(90),
            ),
            ("a letter with no text", "confirmation", letter(0), 1, None),
        ];
        for (name, code, input, pages, last_line) in kinds {
            let info =
                page_info_for_state(&input).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(
                info.pages as usize, pages,
                "{name}: the pages the window says"
            );
            let drawn = sheet_ops_document_for(&input, code)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(
                drawn.pages.len(),
                pages,
                "{name}: the pages the window draws"
            );
            let (pdf, width, height, printed) =
                native_pdf_for(&input, code).unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(printed, pages, "{name}: the pages that print");
            assert!(
                (width - 595.28).abs() < 0.01 && (height - 841.89).abs() < 0.01,
                "{name}"
            );
            let saved = lopdf::Document::load_mem(&pdf).expect("the PDF opens");
            assert_eq!(
                saved.get_pages().len(),
                pages,
                "{name}: the pages of the PDF"
            );
            if let Some(line) = last_line {
                let line = format!("Letter line {line}.");
                let last = drawn.pages.last().expect("a page");
                assert!(last.ops.iter().any(|op| op.text == line), "{name}: {line}");
            }

            let folder = tempfile::tempdir().expect("temp folder");
            let mut state = State::new(folder.path().to_path_buf());
            let events = state.request("key", name.to_owned(), input, code);
            let events = events.unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(events.len(), 1, "{name}");
            assert_eq!(events[0].kind, PrintEventKind::Open, "{name}");
            assert_eq!(events[0].pages as usize, pages, "{name}");
        }
    }

    /// A letter, a form's box and its receipt with characters from a paste: the window draws what
    /// the PDF prints, each character that the print fonts lack as another sign.
    #[test]
    fn any_character_is_the_same_in_the_window_and_the_pdf() {
        let mut mail = mail_of(0);
        mail.subject = "Bayad: \u{20b1}1,000.00 \u{2014} Pe\u{f1}a \u{1f4e7}".to_owned();
        mail.body_text =
            "Ref\u{2011}No\u{202f}7\u{200d} \u{201c}ok\u{201d} \u{2192}\r\n\tTama po.".to_owned();
        let name = BTreeMap::from([(
            "frm2551Qv2018:registeredName".to_owned(),
            "Mu\u{f1}oz\t\u{20b1}5 \u{1f600}".to_owned(),
        )]);
        let letter = PrintState::new(
            bir_sheet::CONFIRMATION_SLUG,
            1,
            BTreeMap::new(),
            Some(mail.clone()),
            false,
        )
        .expect("a letter");
        let form = PrintState::new("2551q-2018", 1, name, Some(mail), false).expect("a form");
        for (input, code) in [(letter, "confirmation"), (form, "2551Q")] {
            let window = sheet_ops_document_for(&input, code).expect("the window's pages");
            let ops = || window.pages.iter().flat_map(|page| &page.ops);
            let mail: Vec<&str> = ops().map(|op| op.text.as_str()).collect();
            for text in [
                "Bayad: P1,000.00 \u{2014} Pe\u{f1}a \u{fffd}",
                "Ref-No 7 \u{201c}ok\u{201d} \u{fffd}",
                "Tama po.",
            ] {
                assert!(mail.contains(&text), "{code} {text}: {mail:?}");
            }
            let drawn: String = mail.concat();
            assert!(
                !drawn.contains(['\t', '\u{20b1}', '\u{1f600}', '\u{1f4e7}', '\u{202f}']),
                "{code}"
            );
            if code == "2551Q" {
                assert!(drawn.contains("MU\u{d1}OZ"), "the name's box: {drawn}");
            }
            let (_, _, _, pages) = native_pdf_for(&input, code).expect("the PDF");
            assert_eq!(pages, window.pages.len(), "{code}");
        }
    }

    #[test]
    fn a_clipped_strip_of_a_made_up_sheet_draws_every_operation_inside_its_clip() {
        let input = PrintState::new("1702q-2018", 1, BTreeMap::new(), None, false).expect("state");
        let mut filled = filled_sheet_for(&input).expect("filled sheet");
        let own_pages = bir_sheet::layout(&filled).expect("laid-out pages").len();
        // A paper's strips follow its own pages, so the last paper's is the last page.
        let paper = filled.papers.last_mut().expect("a paper");
        let page = paper.pages[0].clone();
        paper.strips.push(bir_sheet::FlowStrip {
            kind: bir_sheet::FlowStripKind::Continuation,
            id: "made-up".to_owned(),
            placement: bir_sheet::FlowPlacement::Page,
            width: page.width,
            height: page.height,
            transform: page.transform,
            clip: bir_sheet::writer_visible_clip_rect(page.transform),
            rules: page.rules,
            captions: page.captions,
            cells: Vec::new(),
        });
        let pages = bir_sheet::layout(&filled).expect("laid-out pages");
        assert_eq!(pages.len(), own_pages + 1);
        let document = sheet_ops_document_from(&filled, &pages, "TEST").expect("drawn");
        let drawn = &document.pages.last().expect("the strip's page").ops;
        let laid_out = &pages.last().expect("the strip's page").ops;
        assert!(laid_out.len() > 100, "{} operations", laid_out.len());
        assert_eq!(drawn.len(), laid_out.len(), "no operation is dropped");
        let kinds: Vec<&str> = drawn.iter().map(|op| op.kind.as_str()).collect();
        let clips = |kind: &str| kinds.iter().filter(|other| **other == kind).count();
        assert_eq!((kinds.first(), kinds.last()), (Some(&"clip"), Some(&"pop_clip")));
        assert_eq!((clips("clip"), clips("pop_clip")), (1, 1));
        assert!(drawn[0].w > 1.0, "the clip has its width");
    }

    #[test]
    fn a_group_clip_reaches_the_canvas_with_its_rectangle_and_matrix() {
        let clip: bir_sheet::Op = serde_json::from_value(serde_json::json!({
            "type": "clip",
            "x": 12.5,
            "y": 40.0,
            "w": 300.0,
            "h": 18.25,
            "matrix": [1.0, 0.0, 0.0, 1.0, 7.0, -3.5]
        }))
        .expect("clip operation");
        let pop: bir_sheet::Op =
            serde_json::from_value(serde_json::json!({"type": "pop_clip"})).expect("pop");
        let flat = flat_op(&clip).expect("clip is drawn");
        assert_eq!(flat.kind, "clip");
        assert_eq!((flat.x, flat.y, flat.w, flat.h), (12.5, 40.0, 300.0, 18.25));
        assert_eq!(flat.matrix, vec![1.0, 0.0, 0.0, 1.0, 7.0, -3.5]);
        assert_eq!(flat_op(&pop).expect("pop is drawn").kind, "pop_clip");
    }

    #[test]
    fn clip_operations_must_pair_up_on_each_page() {
        let op = |value: serde_json::Value| -> bir_sheet::Op {
            serde_json::from_value(value).expect("operation")
        };
        let clip = op(serde_json::json!({
            "type": "clip", "x": 0.0, "y": 0.0, "w": 10.0, "h": 10.0,
            "matrix": [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
        }));
        let pop = op(serde_json::json!({"type": "pop_clip"}));
        let rect = op(serde_json::json!({
            "type": "rect", "x": 1.0, "y": 1.0, "w": 2.0, "h": 2.0, "fill": "#000000",
            "stroke": "none", "stroke_width": 0.0, "matrix": [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
        }));
        let kinds = page_ops(&[
            clip.clone(),
            clip.clone(),
            rect.clone(),
            pop.clone(),
            pop.clone(),
            rect.clone(),
        ])
        .expect("nested pairs")
        .into_iter()
        .map(|op| op.kind)
        .collect::<Vec<_>>();
        assert_eq!(
            kinds,
            ["clip", "clip", "rect", "pop_clip", "pop_clip", "rect"]
        );
        assert!(
            page_ops(&[pop.clone(), rect.clone()]).is_err(),
            "a pop without a clip"
        );
        assert!(
            page_ops(&[clip.clone(), rect.clone()]).is_err(),
            "a clip left open"
        );
        assert!(
            page_ops(&[clip, pop.clone(), pop]).is_err(),
            "one pop too many"
        );
    }

    #[test]
    fn sheet_ops_are_derived_from_the_structured_print_state() {
        let input = print_state(1, &[]);
        let document = sheet_ops_document_for(&input, "2551Q").expect("sheet operations");
        assert_eq!(document.form, "2551Q");
        assert!(!document.pages.is_empty());
        assert!(document.pages[0].width > 0.0);
        assert!(document.pages[0].height > 0.0);
        assert!(!document.pages[0].ops.is_empty());
    }

    fn resolved_pdf_object<'a>(
        document: &'a lopdf::Document,
        object: &'a lopdf::Object,
    ) -> Option<&'a lopdf::Object> {
        match object {
            lopdf::Object::Reference(id) => document.get_object(*id).ok(),
            object => Some(object),
        }
    }

    fn pdf_info_string(document: &lopdf::Document, key: &[u8]) -> Option<String> {
        let info = document.trailer.get(b"Info").ok()?;
        let info = resolved_pdf_object(document, info)?.as_dict().ok()?;
        let value = info.get(key).ok()?;
        Some(
            resolved_pdf_object(document, value)?
                .as_string()
                .ok()?
                .into_owned(),
        )
    }

    #[test]
    fn native_pdf_marks_the_form_revision_and_input_envelope() {
        assert_eq!(
            form_revision_for_slug("1702rt-2018c").expect("revision"),
            "2018c"
        );
        let input = print_state(7, &[]);
        let (pdf, _, _, _) = native_pdf_for(&input, "2551Q").expect("native PDF");
        let document = lopdf::Document::load_mem(&pdf).expect("native PDF parses");
        assert_eq!(
            pdf_info_string(&document, b"BirFormRevision").as_deref(),
            Some("2018")
        );
        assert_eq!(
            pdf_info_string(&document, b"BirEnvelopeSha256").as_deref(),
            Some(input.envelope_hash())
        );
    }

    #[test]
    fn canvas_forms_matches_directory_and_is_valid_sorted() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("canvas-forms");
        let mut on_disk: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|name| !name.starts_with('.'))
            .collect();
        on_disk.sort();
        let compiled: Vec<String> = CANVAS_FORMS.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(
            compiled, on_disk,
            "generated CANVAS_FORMS must match nsh/canvas-forms/ exactly"
        );
        for pair in CANVAS_FORMS.windows(2) {
            assert!(
                pair[0] < pair[1],
                "CANVAS_FORMS must be strictly sorted with no duplicates: {:?} >= {:?}",
                pair[0],
                pair[1]
            );
        }
        for &form in CANVAS_FORMS {
            assert!(
                bir_app_api::print_slug_for(form).is_some(),
                "unknown form code in nsh/canvas-forms/: {form}"
            );
        }
    }

    #[test]
    fn canvas_forms_every_entry_has_a_frozen_sheet_and_is_subset_of_frozen_forms() {
        let schema_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../forms/forms-schema.json");
        let raw = std::fs::read_to_string(&schema_path).unwrap();
        let entries: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap();
        let mut frozen_forms: Vec<String> = entries
            .iter()
            .filter_map(|v| v.get("c").and_then(|c| c.as_str()))
            .filter(|code| bir_app_api::print_slug_for(code).is_some())
            .map(str::to_owned)
            .collect();
        frozen_forms.sort();
        frozen_forms.dedup();
        assert!(
            !frozen_forms.is_empty(),
            "forms/forms-schema.json must list forms with frozen sheets"
        );
        for &form in CANVAS_FORMS {
            let slug = bir_app_api::print_slug_for(form)
                .unwrap_or_else(|| panic!("{form} has no frozen print slug"));
            assert!(
                !bir_print::frozen_html::cell_writer_map(slug).is_empty(),
                "{form} ({slug}) has an empty frozen writer map"
            );
            assert!(
                frozen_forms.binary_search(&form.to_owned()).is_ok(),
                "{form} is not in the frozen-sheet form set"
            );
        }
    }

    /// Sorted, validated form codes of every `nsh/canvas-form-tests/<form>.rs` file.
    fn canvas_form_test_codes() -> Vec<String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("canvas-form-tests");
        let mut stems = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let file = entry.file_name().into_string().unwrap();
            if file.starts_with('.') {
                continue;
            }
            assert!(
                entry.path().is_file(),
                "{} must be a regular file",
                entry.path().display()
            );
            let stem = file
                .strip_suffix(".rs")
                .unwrap_or_else(|| panic!("canvas form test {file} is not <form>.rs"));
            stems.push(stem.to_owned());
        }
        validate_canvas_form_names(stems).unwrap()
    }

    #[test]
    fn canvas_form_tests_match_markers() {
        let tests = canvas_form_test_codes();
        let markers: Vec<String> = CANVAS_FORMS.iter().map(|form| (*form).to_owned()).collect();
        let missing: Vec<String> = markers
            .iter()
            .filter(|form| !tests.contains(form))
            .cloned()
            .collect();
        let extra: Vec<String> = tests
            .iter()
            .filter(|form| !markers.contains(form))
            .cloned()
            .collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "canvas form tests must match markers; missing test files for {missing:?}; test files without markers {extra:?}"
        );
    }

    include!("../canvas_forms_validate.rs");

    #[test]
    fn canvas_form_name_validation_rejects_case_collisions_and_lowercase() {
        assert_eq!(
            validate_canvas_form_names([".DS_Store", "2551Q", "0619F"]).unwrap(),
            vec!["0619F", "2551Q"]
        );
        let collision = validate_canvas_form_names(["2551Q", "2551q"]).unwrap_err();
        assert!(
            collision.contains("collision"),
            "unexpected err: {collision}"
        );
        let lowercase = validate_canvas_form_names(["2551q"]).unwrap_err();
        assert!(
            lowercase.contains("uppercase"),
            "unexpected err: {lowercase}"
        );
        let symbol = validate_canvas_form_names(["2551-Q"]).unwrap_err();
        assert!(symbol.contains("uppercase"), "unexpected err: {symbol}");
    }

    #[cfg(target_os = "macos")]
    fn macos_print_state(revision: u64) -> PrintState {
        print_state(
            revision,
            &[
                ("frm2551Qv2018:txtTIN1", "000"),
                ("frm2551Qv2018:registeredName", "PRINT STATE TEST"),
            ],
        )
    }

    /// The final native PDF carries the form revision and input envelope finalize_native_pdf stamps.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_native_pdf_marks_the_form_revision_and_input_envelope() {
        assert_eq!(
            form_revision_for_slug("1702rt-2018c").expect("revision"),
            "2018c"
        );
        let input = macos_print_state(7);
        let (pdf, _, _, _) = native_pdf_for(&input, "2551Q").expect("native PDF");
        let document = lopdf::Document::load_mem(&pdf).expect("native PDF parses");
        assert_eq!(
            pdf_info_string(&document, b"BirFormRevision").as_deref(),
            Some("2018")
        );
        assert_eq!(
            pdf_info_string(&document, b"BirEnvelopeSha256").as_deref(),
            Some(input.envelope_hash())
        );
    }

    /// Save as PDF and Print start from final native bytes made by filled_for, layout and write_pdf, with no web capture.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_macos_pdf_is_the_final_native_pdf_output() {
        let state = macos_print_state(1);
        let (pdf, _, _, _) = native_pdf_for(&state, "2551Q").expect("native PDF");
        assert!(pdf.starts_with(b"%PDF-"));

        let filled = bir_sheet::filled_for(&state).expect("filled sheet");
        let pages = bir_sheet::layout(&filled).expect("laid out sheet");
        let mut fonts = bir_sheet::pdf::Fonts::default();
        let raw = bir_sheet::pdf::write_pdf(&pages, &mut fonts).expect("write_pdf");
        let expectation = native_pdf_expectation(&state, "2551Q", &pages).expect("expectation");
        let (expected, _) = bir_print::pdf_output::finalize_native_pdf(&raw, &expectation)
            .expect("final native PDF");
        assert_eq!(pdf, expected, "the output is exactly the final native PDF");
        assert_eq!(
            native_pdf_for(&state, "2551Q").expect("repeat").0,
            pdf,
            "the final native PDF is deterministic"
        );
    }

    /// The shared PDF handoff returns the same native bytes for the preview's current structured state.
    #[cfg(target_os = "macos")]
    #[test]
    fn pdf_bytes_of_uses_the_final_native_pdf_output() {
        let folder = tempfile::tempdir().expect("temp folder");
        STATE.with(|state| *state.borrow_mut() = State::new(folder.path().to_path_buf()));
        STATE.with(|state| {
            state
                .borrow_mut()
                .request(
                    "2551Q",
                    "BIR Form 2551Q".to_owned(),
                    macos_print_state(1),
                    "2551Q",
                )
                .expect("preview request");
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let (pdf, ..) = runtime.block_on(pdf_bytes_of("2551Q")).expect("PDF bytes");
        let input = macos_print_state(1);
        assert_eq!(pdf, native_pdf_for(&input, "2551Q").expect("native PDF").0);
        STATE.with(|state| state.borrow_mut().close_all());
    }

    /// The private print artifact is a real `job-*` folder with the exact ownership marker the
    /// outside-app-data crash sweep requires. Re-marking it is idempotent because repeated Print
    /// presses reuse the folder.
    #[test]
    fn print_artifacts_are_marked_for_the_crash_sweep() {
        let folder = tempfile::tempdir().expect("temp folder");
        let stem = artifact_stem("2551Q");
        let dir = artifact_dir(folder.path(), &stem);
        let name = dir
            .file_name()
            .and_then(|name| name.to_str())
            .expect("name");
        assert!(name.starts_with("job-"), "{name}");
        write_pdf(&dir, "2551Q", b"pdf").expect("write artifact");
        assert_eq!(
            std::fs::read_to_string(dir.join(".ebirforms-print-job")).expect("marker"),
            format!("ebirforms-print-job-v1\n{name}\n")
        );
        bir_core::platform::mark_print_job_folder(&dir).expect("repeated marking is idempotent");
        write_pdf(&dir, "2551Q", b"pdf").expect("repeated print artifact");
    }

    /// Save as PDF holds the rendered bytes in memory until a target is chosen; cancel writes neither
    /// the target nor the private print handoff.
    #[cfg(target_os = "macos")]
    #[test]
    fn save_as_pdf_writes_nothing_before_a_destination_is_chosen() {
        let folder = tempfile::tempdir().expect("temp folder");
        STATE.with(|state| *state.borrow_mut() = State::new(folder.path().join("print")));
        STATE.with(|state| {
            state
                .borrow_mut()
                .request(
                    "2551Q",
                    "BIR Form 2551Q".to_owned(),
                    macos_print_state(1),
                    "2551Q",
                )
                .expect("preview request");
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        let (pdf, _title, dir, _request, _form) =
            runtime.block_on(pdf_bytes_of("2551Q")).expect("PDF bytes");
        assert!(
            !dir.exists(),
            "rendering in memory created the private handoff folder {}",
            dir.display()
        );
        assert_eq!(write_saved_pdf(None, &pdf).expect("cancel"), None);
        assert!(!dir.exists(), "cancel created the private handoff folder");

        let target = folder.path().join("chosen.pdf");
        let written = write_saved_pdf(Some(target.clone()), &pdf).expect("write");
        assert_eq!(written, Some(target.display().to_string()));
        let saved = std::fs::read(&target).expect("saved PDF");
        assert_eq!(saved, pdf);
        let document = lopdf::Document::load_mem(&saved).expect("saved PDF parses");
        assert_eq!(
            pdf_info_string(&document, b"BirFormRevision").as_deref(),
            Some("2018")
        );
        assert_eq!(
            pdf_info_string(&document, b"BirEnvelopeSha256").as_deref(),
            Some(macos_print_state(1).envelope_hash())
        );
        assert!(
            !dir.exists(),
            "Save as PDF still uses the private handoff folder"
        );
        STATE.with(|state| state.borrow_mut().close_all());
    }

    #[cfg(target_os = "macos")]
    fn lopdf_number(object: &lopdf::Object) -> Option<f64> {
        match object {
            lopdf::Object::Integer(number) => Some(*number as f64),
            lopdf::Object::Real(number) => Some(f64::from(*number)),
            _ => None,
        }
    }

    #[cfg(target_os = "macos")]
    fn first_page_media_height(document: &lopdf::Document, page_id: lopdf::ObjectId) -> f64 {
        document
            .get_dictionary(page_id)
            .ok()
            .and_then(|page| page.get(b"MediaBox").ok())
            .and_then(|media| media.as_array().ok())
            .and_then(|media| Some(lopdf_number(media.get(3)?)? - lopdf_number(media.get(1)?)?))
            .unwrap_or(0.0)
    }

    /// The top-left corner of the full-page sheet rectangle PDFKit drew on the first page of `printed`:
    /// (x from the left edge, gap below the top edge), in points.
    #[cfg(target_os = "macos")]
    fn printed_sheet_corner(printed: &Path, width: f64, height: f64) -> (f64, f64) {
        let document = lopdf::Document::load(printed).expect("printed PDF");
        let page_id = *document.get_pages().values().next().expect("first page");
        let content = document
            .get_and_decode_page_content(page_id)
            .expect("printed page content");
        // Quartz flattens vector input into the output stream, so the sheet's full-page rectangle is the
        // direct measurement of where PDFKit placed the source page: its size pins no scaling, its x/y the
        // translation.
        let rectangle = content
            .operations
            .iter()
            .filter(|operation| operation.operator == "re" && operation.operands.len() == 4)
            .map(|operation| {
                operation
                    .operands
                    .iter()
                    .map(|object| lopdf_number(object).expect("numeric rectangle operand"))
                    .collect::<Vec<_>>()
            })
            .find(|rectangle| {
                (rectangle[2] - width).abs() < 0.01 && (rectangle[3] - height).abs() < 0.01
            })
            .expect("full-page sheet rectangle");
        let output_height = first_page_media_height(&document, page_id);
        (rectangle[0], output_height - (rectangle[1] + rectangle[3]))
    }

    /// Today's print on `main`: the hidden WKWebView captures A4 floored to 793 x 1122 CSS pixels, a
    /// 594.75 x 841.5 pt page with the sheet drawn from its top-left corner.
    #[cfg(target_os = "macos")]
    fn todays_wk_page_pdf() -> Vec<u8> {
        use lopdf::{Document, Object, Stream, dictionary};
        let mut document = Document::with_version("1.7");
        let pages = document.new_object_id();
        let contents = document.add_object(Stream::new(
            dictionary! {},
            b"1 1 1 rg 0 0 594.75 841.5 re f".to_vec(),
        ));
        let page = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages,
            "MediaBox" => vec![0.into(), 0.into(), Object::Real(594.75), Object::Real(841.5)],
            "Contents" => contents,
        });
        document.objects.insert(
            pages,
            Object::Dictionary(
                dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
            ),
        );
        let catalog = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        document.trailer.set("Root", catalog);
        let mut bytes = Vec::new();
        document.save_to(&mut bytes).expect("today's page PDF");
        bytes
    }

    /// Print puts the native PDF's sheet where today's print puts the WKWebView page's sheet. Both go through
    /// the same PDFKit print-to-PDF on this machine: today's 594.75 x 841.5 pt page as `main` prints it (no
    /// media-box move), the native exact-A4 PDF with Print's WK correction. PDFKit centers each page in the
    /// default printer's imageable area, so the absolute placement belongs to the machine; the two corners
    /// must agree within 0.05 pt. No printer and no panel are involved.
    #[cfg(target_os = "macos")]
    #[test]
    fn pdfkit_print_to_pdf_matches_the_wk_oracle_placement() {
        let folder = tempfile::tempdir().expect("temp folder");
        let today_source = folder.path().join("today.pdf");
        let today_output = folder.path().join("today-printed.pdf");
        std::fs::write(&today_source, todays_wk_page_pdf()).expect("today's page PDF");
        mac::print_pdf_to_file(&today_source, &today_output, (0.0, 0.0))
            .expect("PDFKit print-to-PDF of today's page");
        let today = printed_sheet_corner(&today_output, 594.75, 841.5);

        let native_source = folder.path().join("native.pdf");
        let native_output = folder.path().join("native-printed.pdf");
        let (pdf, _, _, _) = native_pdf_for(&macos_print_state(1), "2551Q").expect("native PDF");
        std::fs::write(&native_source, pdf).expect("native PDF");
        mac::print_pdf_to_file(
            &native_source,
            &native_output,
            (mac::WK_ORACLE_MEDIA_BOX_X_PT, mac::WK_ORACLE_MEDIA_BOX_Y_PT),
        )
        .expect("PDFKit print-to-PDF of the native PDF");
        let native = printed_sheet_corner(
            &native_output,
            f64::from(PAPER_WIDTH_PT),
            f64::from(PAPER_HEIGHT_PT),
        );

        assert!(
            (native.0 - today.0).abs() <= 0.05,
            "native x {} is not within 0.05 pt of today's print x {}",
            native.0,
            today.0
        );
        assert!(
            (native.1 - today.1).abs() <= 0.05,
            "native top gap {} is not within 0.05 pt of today's print top gap {}",
            native.1,
            today.1
        );
    }

    /// What the system print panel is asked for: PDFKit's operation for the PDF, A4 with no margins, centered, with
    /// the panel. The panel itself is never opened here (a test never shows the real print dialog).
    #[cfg(target_os = "macos")]
    #[test]
    fn the_print_operation_is_a4_centered_with_no_margins_and_the_panel() {
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::{AnyObject, Bool};
        use objc2_foundation::NSSize;

        let (pdf, _, _, _) = native_pdf_for(&macos_print_state(1), "2551Q").expect("native PDF");
        let folder = tempfile::tempdir().expect("temp folder");
        let path = folder.path().join("sheet.pdf");
        std::fs::write(&path, pdf).expect("write PDF");
        let operation =
            mac::print_operation(&path.display().to_string(), "2551Q").expect("an operation");
        // SAFETY: reading the operation's settings; nothing is shown.
        unsafe {
            let info: Retained<AnyObject> = msg_send![&operation, printInfo];
            let paper: NSSize = msg_send![&info, paperSize];
            let (top, left): (f64, f64) =
                (msg_send![&info, topMargin], msg_send![&info, leftMargin]);
            let panel: Bool = msg_send![&operation, showsPrintPanel];
            let centered_h: Bool = msg_send![&info, isHorizontallyCentered];
            let centered_v: Bool = msg_send![&info, isVerticallyCentered];
            // A4 to the point: a machine with no printer (a CI runner) reports the sheet in whole points, 595 x 842.
            assert!(
                (paper.width - 595.28).abs() < 1.0 && (paper.height - 841.89).abs() < 1.0,
                "paper {paper:?}"
            );
            assert_eq!((top, left), (0.0, 0.0));
            assert!(panel.as_bool());
            assert!(centered_h.as_bool() && centered_v.as_bool());
        }
        assert!(mac::print_operation("/no/such/file.pdf", "2551Q").is_err());
    }

    /// The preview-window marker matches only the view tree carrying the exact window identity.
    #[cfg(target_os = "macos")]
    #[test]
    fn preview_window_identity_marks_one_exact_window_tree() {
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::{AnyClass, AnyObject};
        use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

        // SAFETY: the test owns these AppKit objects; no window is shown and nothing is shared.
        unsafe {
            let view_class = AnyClass::get(c"NSView").expect("NSView");
            let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(10.0, 10.0));
            let root_alloc: objc2::rc::Allocated<AnyObject> = msg_send![view_class, alloc];
            let root: Retained<AnyObject> = msg_send![root_alloc, initWithFrame: frame];
            let child_alloc: objc2::rc::Allocated<AnyObject> = msg_send![view_class, alloc];
            let child: Retained<AnyObject> = msg_send![child_alloc, initWithFrame: frame];
            let _: () = msg_send![&root, addSubview: &*child];
            let wanted = NSString::from_str("print-window-identity:print:2551Q");
            let _: () = msg_send![&child, setAccessibilityIdentifier: &*wanted];
            assert!(mac::view_has_identifier(&root, &wanted));
            let other = NSString::from_str("print-window-identity:print:1701Q");
            assert!(!mac::view_has_identifier(&root, &other));
        }
    }

    /// A preview window that is gone is an error, never a fallback to whichever window is key.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_missing_preview_window_is_a_print_error() {
        let Err(error) = mac::require_preview_window(None) else {
            panic!("a missing preview window produced a parent");
        };
        assert_eq!(error, "The preview window is no longer available.");
    }

    #[test]
    fn linux_paper_choice_detects_portrait_and_landscape_a4() {
        use linux_print_policy::{PaperChoice, classify_paper};
        assert_eq!(
            classify_paper(f64::from(PAPER_WIDTH_PT), f64::from(PAPER_HEIGHT_PT)),
            PaperChoice::A4Portrait
        );
        assert_eq!(
            classify_paper(f64::from(PAPER_HEIGHT_PT), f64::from(PAPER_WIDTH_PT)),
            PaperChoice::A4Landscape
        );
        assert_eq!(
            classify_paper(612.0, 936.0),
            PaperChoice::Custom {
                width_pt: 612.0,
                height_pt: 936.0
            }
        );
    }

    #[test]
    fn linux_parent_window_prefers_preview_over_active_main_window() {
        use linux_print_policy::{WindowCandidate, pick_parent_window_index};
        let windows = [
            WindowCandidate {
                widget_name: "main",
                title: Some("Buwiz Forms"),
                is_secondary: false,
                is_active: true,
                is_visible: true,
            },
            WindowCandidate {
                widget_name: "print:2551Q",
                title: Some("BIR Form 2551Q · Q3 2026"),
                is_secondary: true,
                is_active: false,
                is_visible: true,
            },
        ];
        // Exact widget_name match wins even when the main window became active during async work.
        assert_eq!(
            pick_parent_window_index(&windows, Some("print:2551Q"), "BIR Form 2551Q"),
            Some(1)
        );
        // Title-prefix match wins when widget_name is unset.
        let untitled_id = [
            windows[0],
            WindowCandidate {
                widget_name: "",
                ..windows[1]
            },
        ];
        assert_eq!(
            pick_parent_window_index(&untitled_id, Some("print:2551Q"), "BIR Form 2551Q — Juana"),
            Some(1)
        );
        // Secondary preview window still beats active main window if title differs.
        assert_eq!(
            pick_parent_window_index(&untitled_id, None, "Other"),
            Some(1)
        );
        // Falls back to active main window when no preview window is open.
        assert_eq!(
            pick_parent_window_index(&windows[..1], Some("print:2551Q"), "BIR Form 2551Q"),
            Some(0)
        );
    }

    #[test]
    fn linux_raster_outcome_maps_cancel_and_revocation_to_false() {
        use linux_print_policy::{RasterOutcome, raster_operation_printed};
        assert_eq!(
            raster_operation_printed(RasterOutcome::Cancel, None, true),
            Ok(false)
        );
        assert_eq!(
            raster_operation_printed(RasterOutcome::Apply, None, true),
            Ok(true)
        );
        assert_eq!(
            raster_operation_printed(RasterOutcome::Apply, None, false),
            Ok(false)
        );
        assert_eq!(
            raster_operation_printed(RasterOutcome::InProgress, None, true),
            Ok(true)
        );
        assert_eq!(
            raster_operation_printed(RasterOutcome::Apply, Some("paint failed".to_owned()), true),
            Err("paint failed".to_owned())
        );
        assert_eq!(
            raster_operation_printed(RasterOutcome::Error("cups down".to_owned()), None, true),
            Err("cups down".to_owned())
        );
    }

    #[test]
    fn linux_premultiplied_rgba_converts_in_place_to_cairo_argb32() {
        use linux_print_policy::LinuxRasterPage;
        // Two premultiplied RGBA pixels: (r=10, g=20, b=30, a=255) and (r=50, g=60, b=70, a=128).
        let page =
            LinuxRasterPage::from_premultiplied_rgba(vec![10, 20, 30, 255, 50, 60, 70, 128], 2, 1)
                .expect("argb32");
        assert_eq!((page.width, page.height, page.stride), (2, 1, 8));
        if cfg!(target_endian = "little") {
            assert_eq!(page.argb32, vec![30, 20, 10, 255, 70, 60, 50, 128]);
        } else {
            assert_eq!(page.argb32, vec![255, 10, 20, 30, 128, 50, 60, 70]);
        }
        assert!(LinuxRasterPage::from_premultiplied_rgba(vec![0, 0, 0], 1, 1).is_err());
    }

    #[test]
    fn linux_dialog_registry_dismisses_only_the_revoked_request() {
        use linux_print_policy::DialogRegistry;
        let mut reg = DialogRegistry::default();
        let t1 = reg.register("req-1".to_owned(), "print-dialog");
        let _t2 = reg.register("req-1".to_owned(), "save-dialog");
        let t3 = reg.register("req-2".to_owned(), "other-print-dialog");

        assert_eq!(reg.remove(t1), Some("print-dialog"));
        assert_eq!(reg.remove(t1), None);

        let revoked = reg.take_for_request("req-1");
        assert_eq!(revoked, vec!["save-dialog"]);
        assert!(reg.take_for_request("req-1").is_empty());

        // Another request's dialog is untouched.
        assert_eq!(reg.remove(t3), Some("other-print-dialog"));
    }

    #[test]
    fn mac_paper_spec_sets_iso_a4_and_landscape_orientation() {
        use mac_print_policy::{MacPaperOrientation, classify_mac_paper};
        let portrait = classify_mac_paper(f64::from(PAPER_WIDTH_PT), f64::from(PAPER_HEIGHT_PT));
        assert_eq!(portrait.paper_name, Some("iso-a4"));
        assert_eq!(portrait.orientation, MacPaperOrientation::Portrait);

        let landscape = classify_mac_paper(f64::from(PAPER_HEIGHT_PT), f64::from(PAPER_WIDTH_PT));
        assert_eq!(landscape.paper_name, Some("iso-a4"));
        assert_eq!(landscape.orientation, MacPaperOrientation::Landscape);
        assert!((landscape.width_pt - f64::from(PAPER_HEIGHT_PT)).abs() < 0.01);
        assert!((landscape.height_pt - f64::from(PAPER_WIDTH_PT)).abs() < 0.01);

        let custom_landscape = classify_mac_paper(936.0, 612.0);
        assert_eq!(custom_landscape.paper_name, None);
        assert_eq!(custom_landscape.orientation, MacPaperOrientation::Landscape);
    }

    #[test]
    fn mac_attached_sheet_guard_and_delegate_outcome_are_fail_closed() {
        use mac_print_policy::{can_present_sheet, print_did_run_result};
        assert_eq!(can_present_sheet(false, true), Ok(true));
        assert_eq!(can_present_sheet(true, true), Ok(false));
        assert!(can_present_sheet(false, false).is_err());
        assert!(can_present_sheet(true, false).is_err());

        assert_eq!(print_did_run_result(true, true), Ok(true));
        assert_eq!(print_did_run_result(false, true), Ok(false));
        assert_eq!(print_did_run_result(true, false), Ok(false));
        assert_eq!(print_did_run_result(false, false), Ok(false));
    }

    #[test]
    fn mac_panel_registry_dismisses_only_the_revoked_request() {
        use mac_print_policy::MacPanelRegistry;
        let mut reg = MacPanelRegistry::default();
        let t1 = reg.register("req-a".to_owned(), "sheet-a");
        let _t2 = reg.register("req-a".to_owned(), "save-a");
        let _t3 = reg.register("req-b".to_owned(), "sheet-b");
        assert_eq!(reg.remove(t1), Some("sheet-a"));
        assert_eq!(reg.take_for_request("req-a"), vec!["save-a"]);
        assert!(reg.take_for_request("req-a").is_empty());
        assert_eq!(reg.take_for_request("req-b"), vec!["sheet-b"]);
    }
}
