//! Print preview, the desktop glue (track D3).
//!
//! NSH has no print API, so this file is ours. What the host functions ask (`print_preview_request`,
//! `print_preview_has_live`, `print_preview_live_update`: see `hooks.rs`, which only delegates here) and what the
//! preview window (TSX, `screens/print/`) needs are answered in four parts:
//!
//! 1. **The document.** The filled sheet arrives as static HTML (bir-app-api's `print_sheet` + `static_html`,
//!    script-free). macOS and Windows still write it atomically into a private preview folder because their current
//!    web/picture preview paths read it there. Linux and Android keep it only in memory: their preview, PDF, raster
//!    and print paths read committed sheet data, with the HTML used only as the interim value oracle until lane A.
//! 2. **The live update.** macOS and Windows receive a page patch script as before. Linux and Android receive only
//!    a new revision: the canvas asks for freshly laid-out `PageOps`, so no values travel in an executable patch.
//! 3. **The PDF.** Linux and Android write it with bir-sheet's native painter and validate/stamp it through
//!    bir-print. macOS and Windows keep their WKWebView/WebView2 PDF paths until their committed-canvas lanes pass.
//! 4. **Print.** Linux sends the native PDF directly to printers that accept PDF and otherwise paints bir-sheet's
//!    raster pages in GTK draw-page. Android hands the native PDF bytes to `PrintDocumentAdapter`. macOS and Windows
//!    keep today's system print paths.
//!
//! **What the window shows.** Linux and Android draw the committed sheet's `PageOps` on native canvases; the
//! press-to-field guide uses the same committed sheet cells. macOS and Windows keep today's preview path until their
//! own canvas runs pass. Until lane A lands, today's HTML remains the interim value oracle inside
//! `filled_sheet_for`; on Linux and Android it is held in memory rather than written as `sheet.html`.
//!
//! **The page rule** comes from the committed sheet's paper. For the 44 frozen forms that is A4,
//! 595.28 x 841.89 pt, zero margins; `PageOps::size_pt` is what the PDF, raster and print setup use.
//!
//! Linux: the same committed-sheet layout makes the native PDF. GTK's Unix print dialog sends that file directly to
//! printers that accept PDF; other printers paint lane C's raster pages in draw-page. Other systems answer honestly.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
#[cfg(target_os = "ios")]
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(target_os = "ios")]
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

#[cfg(target_os = "linux")]
use base64::Engine;
use bir_app_api::hooks::PreviewProducer;
use bir_app_api::print_sheet::{PAPER_HEIGHT_PT, PAPER_WIDTH_PT};
use bir_print::html_output::{
    PdfExpectation, merge_single_page_pdfs, normalize_wkpdf_page_from_css_pixels,
};
use nsh_core::file_dialog::{FileFilter, SaveDialog};
use nsh_core::prelude::{Callback, JsObject, PropEnum, Stop, blocking, module, try_os};
use sha2::Digest;

/// The sentence of a device that cannot open a second window.
pub const UNAVAILABLE: &str = "Print preview is not available on this device.";

/// The retired fixed name of the sheet inside a preview's folder; tests still use it for generic files.
#[cfg(test)]
const SHEET: &str = "sheet.html";

#[cfg(target_os = "ios")]
static NATIVE_SHOWN: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

/// Marks this request's system print sheet as up (iOS only).
#[cfg(target_os = "ios")]
fn mark_native_shown(request_id: &str) {
    NATIVE_SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(request_id.to_owned());
}

/// Forgets this request's system print sheet (iOS only).
#[cfg(target_os = "ios")]
fn clear_native_shown(request_id: &str) {
    NATIVE_SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(request_id);
}

/// Whether this request's system print sheet is up. Other platforms never answer true.
fn native_shown(request_id: &str) -> bool {
    #[cfg(target_os = "ios")]
    return NATIVE_SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains(request_id);
    #[cfg(not(target_os = "ios"))]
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
    /// The open preview has a newer document: run the event's script in its page.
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
    /// The file URL of the sheet: what the window's web view loads.
    pub url: String,
    /// The sheet's document, with the first `open` only: the window's web view shows it as its page
    /// (a `file:` URL is never granted to a web view where capabilities are enforced, as in
    /// development, so the page cannot come from the file there; later documents arrive as scripts).
    pub html: String,
    /// A script that brings the open page to the newest document (`update`); empty otherwise.
    pub script: String,
    /// How many documents this preview has shown; grows with every change.
    pub revision: u32,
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

// ------------------------------------------------------------------------------------------------ the document

/// A document taken apart for live updates.
#[derive(Debug, Clone, PartialEq)]
struct Doc {
    /// What is between `<body>` and `</body>`.
    body: String,
    /// The text of every field box (`span.fs`), in order.
    texts: Vec<String>,
    /// The body with those texts taken out: two documents of one shape differ only in their texts.
    shape: String,
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!(" {name}=\"");
    let at = tag.find(&needle)? + needle.len();
    let end = tag[at..].find('"')?;
    Some(&tag[at..at + end])
}

fn empty_doc() -> Doc {
    Doc {
        body: String::new(),
        texts: Vec::new(),
        shape: String::new(),
    }
}

fn parse_doc(html: &str) -> Doc {
    let start = html
        .find("<body")
        .and_then(|at| html[at..].find('>').map(|end| at + end + 1))
        .unwrap_or(0);
    let end = html.rfind("</body>").unwrap_or(html.len()).max(start);
    let body = &html[start..end];
    let (mut texts, mut shape, mut at) = (Vec::new(), String::with_capacity(body.len()), 0);
    while let Some(found) = body[at..].find("<span ") {
        let open = at + found;
        let Some(close) = body[open..].find('>') else {
            break;
        };
        let tag = &body[open..open + close + 1];
        let content = open + close + 1;
        shape.push_str(&body[at..content]);
        at = content;
        if attr(tag, "class").is_some_and(|class| class.split_whitespace().any(|c| c == "fs")) {
            let Some(span_end) = body[content..].find("</span>") else {
                break;
            };
            texts.push(body[content..content + span_end].to_owned());
            at = content + span_end;
        }
    }
    shape.push_str(&body[at..]);
    Doc {
        body: body.to_owned(),
        texts,
        shape,
    }
}

/// Whether `html` is a document with printed pages (a failed fill is empty).
fn has_sheets(html: &str) -> bool {
    html.contains("<div class=\"sheet")
}

/// The script that sets every field box of the open page to `texts` (the page must have as many), then marks the revision.
fn patch_script(texts: &[String], revision: u32) -> String {
    let texts = serde_json::to_string(texts).unwrap_or_else(|_| "[]".to_owned());
    format!(
        "(function(t,r){{var n=document.querySelectorAll(\"span.fs\");if(n.length!==t.length)return \"shape\";\
for(var i=0;i<t.length;i++){{if(n[i].innerHTML!==t[i])n[i].innerHTML=t[i];}}\
document.documentElement.setAttribute(\"data-rev\",String(r));return \"patch\";}})({texts},{revision});"
    )
}

/// The script that replaces the open page's body (a sheet of another shape: a receipt page grew or shrank).
fn body_script(body: &str, revision: u32) -> String {
    let body = serde_json::to_string(body).unwrap_or_else(|_| "\"\"".to_owned());
    format!(
        "(function(h,r){{document.body.innerHTML=h;document.documentElement.setAttribute(\"data-rev\",String(r));\
return \"body\";}})({body},{revision});"
    )
}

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
fn url_for(path: &Path) -> String {
    file_url(&path.to_string_lossy(), cfg!(windows))
}

/// [`url_for`] for a path's text, on Windows (`windows`) or not. A Windows path's backslashes are its separators and
/// its drive keeps the colon, so `C:\Users\x\sheet.html` is `file:///C:/Users/x/sheet.html`, the URL WebView2 loads
/// (encoding both gave `file://C%3A%5CUsers...`, which names no file); a verbatim path (`\\?\C:\...`, what
/// `canonicalize` gives) loses its prefix, and a share (`\\server\share\...`) puts its server in the URL's host.
/// Elsewhere a backslash is a character of a name and is encoded with the rest.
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

fn sheet_file_name(stem: &str) -> String {
    format!("{stem}-sheet.html")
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

fn artifact_paths(root: &Path, stem: &str) -> (PathBuf, PathBuf) {
    let dir = root.join(stem);
    let sheet = dir.join(sheet_file_name(stem));
    (dir, sheet)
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

/// Writes `text` to `path` so that a reader sees the old file or the new one, never half of it. The folder and the file are
/// this user's only (a filled return is in them).
fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    private_dir(dir)?;
    let temp = path.with_extension("tmp");
    write_private(&temp, text.as_bytes())?;
    std::fs::rename(&temp, path)
}

/// Writes the print PDF of a preview into its private folder, named by form
/// plus a random id rather than any window or sheet title.
// Windows and Linux print the sheet themselves (`windows_print::print_document`, `linux_print::print_document`), so
// only the tests write a PDF there.
#[cfg_attr(
    all(any(all(windows, target_env = "msvc"), target_os = "linux"), not(test)),
    allow(dead_code)
)]
fn write_pdf(dir: &Path, form: &str, pdf: &[u8]) -> std::io::Result<PathBuf> {
    private_dir(dir)?;
    // Reuse the random private preview folder's own stem for its one PDF. Repeated Print presses
    // then replace that file instead of leaving one random PDF copy each until the window closes.
    let stem = dir
        .file_name()
        .and_then(|name| name.to_str())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("{}-print", sanitize(form)));
    let path = dir.join(format!("{stem}.pdf"));
    write_private(&path, pdf)?;
    Ok(path)
}

/// Deletes a temporary print folder on every exit path. The folder can hold a
/// filled return's PDF, so it must not survive a failed print handoff.
#[cfg(any(target_os = "linux", test))]
struct PrintJobDir(PathBuf);

#[cfg(any(target_os = "linux", test))]
impl Drop for PrintJobDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ------------------------------------------------------------------------------------------------ the previews

/// One open preview.
struct Preview {
    request: PreviewRequest,
    dir: PathBuf,
    sheet: PathBuf,
    title: String,
    /// The return's form code ("2551Q"), for the canvas gate.
    form: String,
    /// The document the window shows now (the file holds the same).
    html: String,
    texts: Vec<String>,
    shape: String,
    revision: u32,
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
    url: &str,
    script: String,
    revision: u32,
    html: &str,
) -> PrintEvent {
    let info = page_info(html);
    PrintEvent {
        kind,
        key: key.to_owned(),
        request_id: String::new(),
        title: title.to_owned(),
        url: url.to_owned(),
        html: if revision == 1 {
            html.to_owned()
        } else {
            String::new()
        },
        script,
        revision,
        pages: info.pages,
        paper: info.paper,
        paper_width: info.paper_width,
        sheet: info.sheet,
        zoom: info.zoom,
        message: None,
    }
}

/// Whether this platform still writes the preview HTML for a web view or CPU-picture preview.
/// Linux and Android keep it only in memory for the committed-sheet canvas/print path.
fn writes_preview_sheet_file() -> bool {
    !cfg!(any(target_os = "linux", target_os = "android"))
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

    #[cfg(all(test, target_os = "android"))]
    fn sheet_path(&self, key: &str) -> PathBuf {
        self.previews
            .get(key)
            .map(|open| open.sheet.clone())
            .unwrap_or_else(|| self.root.join(sanitize(key)).join(SHEET))
    }

    /// A preview was asked for: the events the host hears. A key already open gets a newer document in place.
    fn request(
        &mut self,
        key: &str,
        title: String,
        html: String,
        form: &str,
    ) -> Result<Vec<PrintEvent>, String> {
        // Print.listen can run before the door has named this engine's scratch
        // database. Choose the live previews folder only when the first artifact
        // is written, never at listener startup.
        if self.root.as_os_str().is_empty() {
            self.root = print_work_dir();
        }
        let (dir, path) = match self.previews.get(key) {
            Some(open) => (open.dir.clone(), open.sheet.clone()),
            None => artifact_paths(&self.root, &artifact_stem(key)),
        };
        private_dir(&self.root).map_err(|error| format!("Could not write the preview: {error}"))?;
        let file_backed = writes_preview_sheet_file();
        if file_backed {
            write_atomic(&path, &html)
                .map_err(|error| format!("Could not write the preview: {error}"))?;
        }
        let url = if file_backed {
            url_for(&path)
        } else {
            String::new()
        };
        let doc = if file_backed {
            parse_doc(&html)
        } else {
            empty_doc()
        };
        self.sequence += 1;
        let request = PreviewRequest {
            id: format!("{}-{}", self.generation, self.sequence),
            live: Arc::new(AtomicBool::new(true)),
        };
        let mut events = Vec::new();
        match self.previews.get_mut(key) {
            None => {
                events.push(event(
                    PrintEventKind::Open,
                    key,
                    &title,
                    &url,
                    String::new(),
                    1,
                    &html,
                ));
                self.previews.insert(
                    key.to_owned(),
                    Preview {
                        request: request.clone(),
                        dir,
                        sheet: path,
                        title,
                        form: form.to_owned(),
                        html,
                        texts: doc.texts,
                        shape: doc.shape,
                        revision: 1,
                    },
                );
            }
            Some(open) => {
                open.request.revoke();
                open.request = request.clone();
                open.revision += 1;
                let script = if !file_backed {
                    String::new()
                } else if open.shape == doc.shape && open.texts.len() == doc.texts.len() {
                    patch_script(&doc.texts, open.revision)
                } else {
                    body_script(&doc.body, open.revision)
                };
                events.push(event(
                    PrintEventKind::Open,
                    key,
                    &title,
                    &url,
                    String::new(),
                    open.revision,
                    &html,
                ));
                events.push(event(
                    PrintEventKind::Update,
                    key,
                    &title,
                    &url,
                    script,
                    open.revision,
                    &html,
                ));
                open.title = title;
                open.form = form.to_owned();
                open.html = html;
                open.texts = doc.texts;
                open.shape = doc.shape;
            }
        }
        for event in &mut events {
            event.request_id = request.id.clone();
            if !file_backed {
                event.html.clear();
            }
        }
        Ok(events)
    }

    /// The document changed (an edit in the form): the event that brings the window up to it. None when nothing came
    /// (a failed fill is empty), when it is the document already shown, or when no preview of that key is open.
    fn update(&mut self, key: &str, html: String) -> Vec<PrintEvent> {
        let Some(open) = self.previews.get_mut(key) else {
            return Vec::new();
        };
        let path = open.sheet.clone();
        // A fill that failed answers nothing: what is shown stays.
        if !has_sheets(&html) || html == open.html {
            return Vec::new();
        }
        if writes_preview_sheet_file()
            && let Err(error) = write_atomic(&path, &html)
        {
            tracing::warn!(%error, "print preview: could not write the new document");
            return Vec::new();
        }
        let file_backed = writes_preview_sheet_file();
        let doc = if file_backed {
            parse_doc(&html)
        } else {
            empty_doc()
        };
        open.revision += 1;
        let script = if !file_backed {
            String::new()
        } else if open.shape == doc.shape && open.texts.len() == doc.texts.len() {
            patch_script(&doc.texts, open.revision)
        } else {
            body_script(&doc.body, open.revision)
        };
        let url = if writes_preview_sheet_file() {
            url_for(&path)
        } else {
            String::new()
        };
        let mut update = event(
            PrintEventKind::Update,
            key,
            &open.title,
            &url,
            script,
            open.revision,
            &html,
        );
        update.request_id = open.request.id.clone();
        open.html = html;
        open.texts = doc.texts;
        open.shape = doc.shape;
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

/// `print_preview_request`: open the preview of the sheet at `path`, or refresh the one open for `key`. The file at `path`
/// (bir-app-api's `data_dir()/previews/bir-<form>-<year>-<ts>-preview.html`, a filled return) is this host's to dispose of: it is read once
/// and deleted at once, whatever comes next (the old shell's own hook keeps its file; this one is only the NSH app's).
pub(crate) fn request(path: PathBuf, title: String, key: String, form: &str) {
    let read = std::fs::read_to_string(&path);
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!(path = %path.display(), %error, "print preview: cannot delete the source sheet");
        }
        _ => {}
    }
    let Some(backend) = backend() else {
        tracing::warn!(path = %path.display(), "the print preview has no window host (screens/print/host is not loaded)");
        return;
    };
    #[cfg(target_os = "android")]
    if Print::native_preview() {
        let result = read
            .map_err(|error| format!("Could not read the print sheet: {error}"))
            .and_then(|html| {
                if !has_sheets(&html) {
                    return Err("The print sheet is empty or has no pages.".to_owned());
                }
                crate::print_android::invalidate();
                STATE.with(|state| {
                    let mut state = state.borrow_mut();
                    state.close_all();
                    state.request(
                        &key,
                        title.clone(),
                        bir_app_api::static_html::staticize_if_needed(html),
                        form,
                    )
                })
            });
        match result {
            Ok(events) => events.into_iter().for_each(|event| backend.emit(event)),
            Err(error) => {
                let mut said = event(
                    PrintEventKind::Unavailable,
                    &key,
                    &title,
                    "",
                    String::new(),
                    0,
                    "",
                );
                said.message = Some(error);
                backend.emit(said);
            }
        }
        return;
    }
    if !device_has_windows() && !previews_natively() {
        let mut said = event(
            PrintEventKind::Unavailable,
            &key,
            &title,
            "",
            String::new(),
            0,
            "",
        );
        said.message = Some(UNAVAILABLE.to_owned());
        backend.emit(said);
        return;
    }
    let html = match read {
        Ok(html) => bir_app_api::static_html::staticize_if_needed(html),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "print preview: cannot read the sheet");
            return;
        }
    };
    match STATE.with(|state| state.borrow_mut().request(&key, title, html, form)) {
        Ok(events) => events.into_iter().for_each(|event| backend.emit(event)),
        Err(error) => tracing::warn!(%error, "print preview"),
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

/// `print_preview_live_update`: make the newer document, then bring the window up to it. A host function is a synchronous
/// call of the engine, with no task to hand work to, so the fill runs here: about 35 ms for a 2551Q (808 boxes, 490 KB)
/// in a debug build, less in a release one. The page itself is patched by script, not reloaded.
pub(crate) fn live_update(key: &str, produce: PreviewProducer, started: Instant) {
    let Some(backend) = backend() else {
        return;
    };
    if !STATE.with(|state| state.borrow().previews.contains_key(key)) {
        return;
    }
    let html = produce();
    let events = STATE.with(|state| state.borrow_mut().update(key, html));
    tracing::debug!(
        key,
        elapsed_ms = started.elapsed().as_millis() as u64,
        sent = events.len(),
        "print preview followed an edit"
    );
    events.into_iter().for_each(|event| backend.emit(event));
}

/// The document and title of `key`'s preview, and its sheet file.
fn snapshot(key: &str) -> Option<(String, String, PathBuf, String)> {
    STATE.with(|state| {
        let state = state.borrow();
        let open = state.previews.get(key)?;
        Some((
            open.html.clone(),
            open.title.clone(),
            open.sheet.clone(),
            open.form.clone(),
        ))
    })
}

/// The liveness token of `key`'s preview, checked after blocking work as `pdf_with` does.
fn preview_request(key: &str) -> Option<PreviewRequest> {
    STATE.with(|state| {
        state
            .borrow()
            .previews
            .get(key)
            .map(|open| open.request.clone())
    })
}

// ------------------------------------------------------------------------------------------------ the PDF

// The five items below are what the macOS PDF maker (`mac`) and the tests use; elsewhere nothing makes a PDF yet
// (`platform_pdf`), so they are allowed to stand unused there instead of warning.

/// CSS pixels per PDF point: WebKit captures one point per CSS pixel, the sheets are laid out at 96 per inch.
#[cfg_attr(
    not(any(test, target_os = "macos", target_os = "ios")),
    allow(dead_code)
)]
const CSS_PER_PT: f64 = 96.0 / 72.0;

/// The capture rectangle of one sheet in CSS pixels: A4, rounded down to whole pixels as WebKit emits it.
#[cfg_attr(
    not(any(test, target_os = "macos", target_os = "ios")),
    allow(dead_code)
)]
fn capture_size() -> (f64, f64) {
    (
        (f64::from(PAPER_WIDTH_PT) * CSS_PER_PT).floor(),
        (f64::from(PAPER_HEIGHT_PT) * CSS_PER_PT).floor(),
    )
}

/// Pins every sheet to A4 with no screen gaps, so that sheet i starts at i times the paper height and each
/// capture is exactly one page.
#[cfg_attr(
    not(any(test, target_os = "macos", target_os = "ios")),
    allow(dead_code)
)]
const CAPTURE_CSS: &str = "<style id=\"pdf-capture\">html,body{width:595.28pt !important;margin:0 !important;padding:0 !important;background:#fff !important}\
.sheet{margin:0 !important;box-shadow:none !important;height:841.89pt !important}.sheet::after{content:none !important}</style>";

/// The document with the capture style last in its head.
#[cfg_attr(
    not(any(test, target_os = "macos", target_os = "ios")),
    allow(dead_code)
)]
fn for_capture(html: &str) -> String {
    match html.rfind("</head>") {
        Some(at) => format!("{}{CAPTURE_CSS}{}", &html[..at], &html[at..]),
        None => format!("{CAPTURE_CSS}{html}"),
    }
}

/// The form revision the frozen print document declares, plus the hash of the exact print
/// document envelope (markup and values) whose render the PDF evidence binds.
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
#[cfg_attr(
    not(any(test, target_os = "macos", target_os = "ios")),
    allow(dead_code)
)]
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

/// One sheet as a PNG data URL: Windows's CPU preview picture, and the input
/// GTK's draw-page fallback paints on Linux.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetImage {
    /// The picture: a PNG in a `data:` URI.
    pub src: String,
    /// Its width at 100%, in points of the window (CSS pixels of the sheet).
    pub width: f64,
    /// Its height at 100%.
    pub height: f64,
}

/// A preview's document parsed for native drawing: what `SheetPage` (TSX)
/// paints with a canvas instead of a web view. Produced by `sheetdoc::parse`
/// from the same static HTML the page loads.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetDocument {
    /// One per `.sheet` (one printed page of paper). Empty for a document the canvases do not
    /// draw (`sheet_document_for`: another form, or a document they cannot draw whole): the window
    /// then shows it as it did before them.
    pub sheets: Vec<SheetPaper>,
    /// The return's form code ("2551Q").
    pub form: String,
}

/// One `.sheet`: the paper box and the form pages fitted onto it.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetPaper {
    /// `data-preview-label` ("Page 1 of 2"), drawn as the sheet's corner tag on screen.
    pub label: String,
    /// A flow sheet grows with its content instead of a fixed A4 height.
    pub flow: bool,
    /// Paper size in points (595.28 x 840.89 for A4).
    pub width: f64,
    pub height: f64,
    /// The form `.page`s on the paper, top to bottom.
    pub pages: Vec<SheetFormPage>,
}

/// One `.page` (the form, e.g. 612x936 Folio) fitted onto its sheet.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetFormPage {
    /// Form-page point -> sheet point affine `[a,b,c,d,e,f]`; apply with `ctx.transform`.
    pub transform: Vec<f64>,
    /// The `.rl` rule layer in document order.
    pub rules: Vec<SheetRule>,
    /// `.t` caption runs (they paint under the cells).
    pub texts: Vec<SheetText>,
    /// `.fi.fs` field values (they paint over the captions).
    pub fields: Vec<SheetText>,
    /// The fillable cells with their writer keys, in form-page points, for the
    /// preview's hover/click hit testing (the desktop field links).
    pub cells: Vec<SheetCell>,
}

/// One `<rect>`, `<path>`, or `<image>` of the `.rl` svg layer.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetRule {
    /// `true` for `<image>` (draw `href`), `false` for `<rect>` or `<path>`.
    pub image: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// The element's CSS fill color (`#000000`).
    pub fill: String,
    /// The image's `data:` URI.
    pub href: String,
    /// The `<path>` element's `d` attribute, empty for `<rect>`/`<image>`.
    pub path: String,
    /// The element's CSS stroke color, empty when absent.
    pub stroke: String,
    /// The element's `stroke-width` in points, `0.0` when absent.
    pub stroke_width: f64,
    /// The element's `fill-rule` (`"evenodd"` or empty).
    pub fill_rule: String,
    /// The svg element's `matrix(...)`, identity `[1,0,0,1,0,0]` when absent.
    pub matrix: Vec<f64>,
}

/// A positioned text run, resolved to points by `sheetdoc`.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetText {
    /// The element id (`p1t0`, `p1c4-s2`), for tests.
    pub id: String,
    pub text: String,
    /// Box top-left in form-page points (the field's content box, or the `.t` div's left/top).
    pub x: f64,
    pub y: f64,
    /// The alignment box (fields only; 0 for captions).
    pub w: f64,
    pub h: f64,
    /// Canvas font family ("Arimo", "Tinos").
    pub family: String,
    /// Font size in points.
    pub size: f64,
    /// Font weight (400/700).
    pub weight: u16,
    pub italic: bool,
    /// CSS color (`#000000`).
    pub color: String,
    /// 0 left, 1 center, 2 right (canvas `textAlign`).
    pub align: u32,
    /// Pass with `textBaseline: "middle"`: the line box's vertical centre.
    pub mid_y: f64,
    /// `transform-origin` in points relative to (`x`, `y`).
    pub origin: Vec<f64>,
    /// The element's `transform` affine `[a,b,c,d,e,f]` (identity when none).
    pub transform: Vec<f64>,
    /// CSS `letter-spacing` in points, 0.0 when none.
    pub letter_spacing: f64,
    /// CSS `word-spacing` in points, 0.0 when none.
    pub word_spacing: f64,
    /// CSS `line-height` in points.
    pub line_height: f64,
    /// Whether CSS `white-space` wraps lines by box width.
    pub wrap: bool,
}

fn sheet_text(t: crate::sheetdoc::Text) -> SheetText {
    SheetText {
        id: t.id,
        text: t.text,
        x: t.x,
        y: t.y,
        w: t.w,
        h: t.h,
        family: t.family,
        size: t.size,
        weight: t.weight,
        italic: t.italic,
        color: t.color,
        align: t.align,
        mid_y: t.mid_y,
        origin: t.origin.to_vec(),
        transform: t.transform.to_vec(),
        letter_spacing: t.letter_spacing,
        word_spacing: t.word_spacing,
        line_height: t.line_height,
        wrap: t.wrap,
    }
}

/// The static document of `form` for the canvas preview (the HTML->NSH spike). Parsed only where
/// the canvases draw the form: `form` (a form code) resolves the print slug's cell writer map, so
/// the parsed pages carry their cells' writer keys for the desktop field links. Any other form's
/// document names the form and holds no sheets: its HTML is not read, so the canvases cost and
/// change nothing in a preview they do not draw.
///
/// Nor do the canvases draw a document they cannot draw whole. They draw what the parser reads:
/// captions, fields and rules. A document with other words in a sheet (a confirmed return's receipt
/// page, a plain continuation table, the "Test send: not filed" strip), with a caption or a value the
/// parser has no place for, or with a flow sheet, whose height only an HTML layout gives, holds no
/// sheets either: the window shows it as it did before the canvases, with nothing left out.
fn sheet_document_for(form: &str, html: &str) -> SheetDocument {
    let kept = || SheetDocument {
        sheets: Vec::new(),
        form: form.to_owned(),
    };
    if !CANVAS_FORMS.contains(&form) {
        return kept();
    }
    let writers = bir_app_api::print_slug_for(form)
        .map(bir_print::frozen_html::cell_writer_map)
        .unwrap_or_default();
    let parsed = crate::sheetdoc::parse_with_writers(html, &writers);
    if parsed.unread.is_some() || parsed.sheets.iter().any(|sheet| sheet.flow) {
        return kept();
    }
    let mut doc = sheet_document_of(parsed);
    doc.form = form.to_owned();
    doc
}

/// The parsed sheets as the canvases take them (the HTML->NSH spike).
fn sheet_document_of(doc: crate::sheetdoc::SheetDoc) -> SheetDocument {
    SheetDocument {
        form: String::new(),
        sheets: doc
            .sheets
            .into_iter()
            .map(|s| SheetPaper {
                label: s.label,
                flow: s.flow,
                width: s.width,
                height: s.height,
                pages: s
                    .pages
                    .into_iter()
                    .map(|p| SheetFormPage {
                        transform: p.transform.to_vec(),
                        rules: p
                            .rules
                            .into_iter()
                            .map(|r| SheetRule {
                                image: r.image,
                                x: r.x,
                                y: r.y,
                                w: r.w,
                                h: r.h,
                                fill: r.fill,
                                href: r.href,
                                path: r.path,
                                stroke: r.stroke,
                                stroke_width: r.stroke_width,
                                fill_rule: r.fill_rule,
                                matrix: r.matrix.to_vec(),
                            })
                            .collect(),
                        texts: p.texts.into_iter().map(sheet_text).collect(),
                        fields: p.fields.into_iter().map(sheet_text).collect(),
                        cells: p
                            .cells
                            .into_iter()
                            .map(|c| SheetCell {
                                id: c.id,
                                writer_key: c.writer_key,
                                x: c.x,
                                y: c.y,
                                w: c.w,
                                h: c.h,
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect(),
    }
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
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetOpsDocument {
    /// One printed A4 page, in print order.
    pub pages: Vec<SheetOpsPage>,
    /// The return's form code ("2551Q").
    pub form: String,
}

/// One printed page of a [`SheetOpsDocument`].
#[derive(Debug, Clone, PartialEq, JsObject)]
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

/// One drawing operation. `kind` is `rect`, `path`, `image` or `text`; fields of the other kinds
/// are empty or zero. Keeping one flat object preserves the operation order without a JS enum.
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct SheetOp {
    /// `rect`, `path`, `image` or `text`.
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

fn text_data_of_html(field: crate::sheetdoc::Text) -> bir_sheet::TextData {
    bir_sheet::TextData {
        id: field.id,
        text: field.text,
        x: field.x,
        y: field.y,
        w: field.w,
        h: field.h,
        face: field.family,
        size: field.size,
        weight: field.weight,
        italic: field.italic,
        colour: field.color,
        align: match field.align {
            1 => bir_sheet::TextAlign::Center,
            2 => bir_sheet::TextAlign::Right,
            _ => bir_sheet::TextAlign::Left,
        },
        // The oracle's field text is centred in its content box. Its `mid_y` is
        // therefore the contract's middle anchor, not an alphabetic baseline.
        anchor: bir_sheet::TextAnchor::Middle,
        anchor_y: field.mid_y,
        pivot: field.origin,
        transform: field.transform,
        letter_spacing: field.letter_spacing,
        word_spacing: field.word_spacing,
        line_height: field.line_height,
        wrap: field.wrap,
        clip: true,
    }
}

/// The bounding box of a simple SVG path's coordinate pairs. This intentionally mirrors
/// the frozen HTML oracle's separator stripping: those dot paths carry absolute coordinates
/// and no transform, so a conservative pair scan is enough and malformed paths are kept.
fn svg_path_bbox(d: &str) -> Option<(f64, f64, f64, f64)> {
    let mut nums = Vec::new();
    let mut cur = String::new();
    for ch in d.chars() {
        if ch.is_ascii_digit() || ch == '.' || (ch == '-' && cur.is_empty()) {
            cur.push(ch);
        } else {
            if !cur.is_empty() {
                if let Ok(v) = cur.parse::<f64>() {
                    nums.push(v);
                }
                cur.clear();
            }
            if ch == '-' {
                cur.push(ch);
            }
        }
    }
    if !cur.is_empty() {
        if let Ok(v) = cur.parse::<f64>() {
            nums.push(v);
        }
    }
    if nums.len() < 4 {
        return None;
    }
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for pair in nums.as_chunks::<2>().0 {
        min_x = min_x.min(pair[0]);
        max_x = max_x.max(pair[0]);
        min_y = min_y.min(pair[1]);
        max_y = max_y.max(pair[1]);
    }
    Some((min_x, max_x, min_y, max_y))
}

/// Removes the separator art inside generated overflow rectangles, mirroring the frozen
/// HTML oracle. Narrow vertical rules owned by the rectangle are removed; rules spanning
/// neighbouring rows are split at the rectangle's vertical edges. Wide horizontal grid and
/// outer-border rules stay intact. Small dot paths and preprinted dot captions in the same
/// interior are separator art too.
fn strip_overflow_rect_rules(filled_page: &mut bir_sheet::FilledPage, boxes: &[[f64; 4]]) {
    if boxes.is_empty() {
        return;
    }
    let mut rules = Vec::with_capacity(filled_page.rules.len());
    for rule in std::mem::take(&mut filled_page.rules) {
        match rule {
            bir_sheet::RuleData::Rect(rect) => {
                let mut segments = vec![(rect.y, rect.y + rect.h)];
                let mut modified = false;
                for &[bl, bt, br, bb] in boxes {
                    let box_w = br - bl;
                    if rect.x > bl + 1.2
                        && rect.x + rect.w < br - 1.2
                        && rect.w < box_w * 0.5
                    {
                        let mut next = Vec::new();
                        for (sy0, sy1) in segments {
                            if sy1 <= bt - 1.5 || sy0 >= bb + 2.5 {
                                next.push((sy0, sy1));
                            } else if sy0 >= bt - 1.5 && sy1 <= bb + 2.5 {
                                modified = true;
                            } else {
                                modified = true;
                                if sy0 < bt {
                                    next.push((sy0, bt));
                                }
                                if sy1 > bb {
                                    next.push((bb, sy1));
                                }
                            }
                        }
                        segments = next;
                    }
                }
                if modified {
                    for (sy0, sy1) in segments {
                        let h = sy1 - sy0;
                        if h >= 0.2 {
                            let mut segment = rect.clone();
                            segment.y = sy0;
                            segment.h = h;
                            rules.push(bir_sheet::RuleData::Rect(segment));
                        }
                    }
                } else {
                    rules.push(bir_sheet::RuleData::Rect(rect));
                }
            }
            bir_sheet::RuleData::Path(path) => {
                let dot = svg_path_bbox(&path.d).is_some_and(|(x0, x1, y0, y1)| {
                    if x1 - x0 > 5.0 || y1 - y0 > 5.0 {
                        return false;
                    }
                    let cx = (x0 + x1) * 0.5;
                    let cy = (y0 + y1) * 0.5;
                    boxes.iter().any(|&[bl, bt, br, bb]| {
                        cx > bl + 1.2 && cx < br - 1.2 && cy >= bt - 1.0 && cy <= bb + 2.0
                    })
                });
                if !dot {
                    rules.push(bir_sheet::RuleData::Path(path));
                }
            }
            other => rules.push(other),
        }
    }
    filled_page.rules = rules;
    filled_page.captions.retain(|caption| {
        let dot = matches!(
            caption.text.trim(),
            "." | "\u{25cf}" | "\u{2022}" | "\u{00b7}"
        );
        !(dot
            && boxes.iter().any(|&[bl, bt, br, bb]| {
                caption.x > bl + 1.0
                    && caption.x < br - 1.0
                    && caption.y >= bt - 2.0
                    && caption.y < bb - 1.5
            }))
    });
}

/// Attaches the values today's HTML oracle carries to the committed sheet's matching input ids.
/// This is deliberately only the interim fill seam: lane A replaces it with data-to-fill logic,
/// and sheetdoc/HTML leave with it. Values of dynamic continuation or receipt markup have no
/// static input id and are not attached; those strips are lane A's `FlowStrip`s.
fn attach_html_values(
    filled: &mut bir_sheet::FilledSheet,
    parsed: crate::sheetdoc::SheetDoc,
) -> Result<(usize, usize), String> {
    let mut expected = 0;
    let mut attached = 0;
    for (paper_at, sheet) in parsed.sheets.into_iter().enumerate() {
        for (page_at, page) in sheet.pages.into_iter().enumerate() {
            if !page.fields.is_empty()
                && filled
                    .papers
                    .get(paper_at)
                    .and_then(|paper| paper.pages.get(page_at))
                    .is_none()
            {
                return Err(format!(
                    "The printed document has fields on page {} of paper {}, but the committed sheet has no such page.",
                    page_at + 1,
                    paper_at + 1
                ));
            }
            let Some(filled_page) = filled
                .papers
                .get_mut(paper_at)
                .and_then(|paper| paper.pages.get_mut(page_at))
            else {
                continue;
            };
            let mut overflow_boxes = page.overflow_rects.clone();
            overflow_boxes.extend(
                page.fields
                    .iter()
                    .filter_map(|field| field.overflow_rect_box),
            );
            strip_overflow_rect_rules(filled_page, &overflow_boxes);
            for field in page.fields {
                expected += 1;
                let input_id = field.id.clone();
                let text = text_data_of_html(field);
                let mut found = false;
                for cell in &mut filled_page.cells {
                    let direct = cell.cell.inputs.iter().any(|input| input.id == input_id);
                    // A generated overflow rectangle names its owning cell rather than one
                    // input inside it. It is one complete run over that cell, not one comb slot.
                    let owner = cell.cell.id == input_id
                        && (!cell.cell.inputs.is_empty() || !cell.cell.comb_slots.is_empty());
                    let slot = if owner {
                        None
                    } else {
                        cell.cell.comb_slots.iter().find_map(|slot| {
                            slot.input
                                .as_ref()
                                .filter(|input| input.id == input_id)
                                .map(|_| slot.index)
                        })
                    };
                    if direct || owner || slot.is_some() {
                        cell.runs.push(bir_sheet::FilledTextRun {
                            input_id: Some(input_id.clone()),
                            slot_index: slot,
                            text,
                        });
                        attached += 1;
                        found = true;
                        break;
                    }
                }
                if !found {
                    return Err(format!(
                        "The committed sheet has no input or comb slot for printed field {input_id}."
                    ));
                }
            }
        }
    }
    Ok((attached, expected))
}

/// The committed sheet of `form`, filled through the interim HTML-oracle seam.
fn filled_sheet_for(form: &str, html: &str) -> Result<bir_sheet::FilledSheet, String> {
    let slug = bir_app_api::print_slug_for(form)
        .ok_or_else(|| format!("The form {form} has no committed sheet."))?;
    let data = bir_sheet::embedded_sheet(slug)
        .map_err(|error| format!("The committed sheet {slug} could not be read: {error}"))?;
    let mut filled = bir_sheet::FilledSheet::empty(&data);
    let parsed = crate::sheetdoc::parse_with_writers(html, &Default::default());
    if parsed.unread.is_some() {
        return Err(
            "The printed document has continuation, receipt, or warning content that the committed sheet does not carry yet."
                .to_owned(),
        );
    }
    let (attached, expected) = attach_html_values(&mut filled, parsed)?;
    if attached != expected {
        return Err(format!(
            "The committed sheet attached {attached} of {expected} printed values."
        ));
    }
    Ok(filled)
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
/// PageOps`, flattened only at the JS boundary. Until lane A lands, the fill's values come from
/// today's HTML oracle through `attach_html_values`; the geometry and paint order never do.
fn sheet_ops_document_for(form: &str, html: &str) -> Result<SheetOpsDocument, String> {
    let filled = filled_sheet_for(form, html)?;
    let pages = bir_sheet::layout(&filled)
        .map_err(|error| format!("The committed sheet did not lay out: {error}"))?;
    let metas = page_metas(&filled)?;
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
            ops: page.ops.iter().map(flat_op).collect::<Result<_, _>>()?,
            cells: meta.cells,
        });
    }
    Ok(SheetOpsDocument {
        pages: out,
        form: form.to_owned(),
    })
}

/// The laid-out pages of the same committed-sheet fill the canvas draws.
fn native_pages_for(form: &str, html: &str) -> Result<Vec<bir_sheet::PageOps>, String> {
    let filled = filled_sheet_for(form, html)?;
    bir_sheet::layout(&filled)
        .map_err(|error| format!("The committed sheet did not lay out: {error}"))
}

/// The native PDF bytes of already laid-out committed-sheet pages.
fn native_pdf_pages_for(
    form: &str,
    html: &str,
    pages: &[bir_sheet::PageOps],
) -> Result<(Vec<u8>, f64, f64, usize), String> {
    let mut fonts = bir_sheet::pdf::Fonts::default();
    let bytes = bir_sheet::pdf::write_pdf(pages, &mut fonts)
        .map_err(|error| format!("The native PDF could not be written: {error}"))?;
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
    let expectation = print_pdf_expectation(html, form, pages.len(), width, height)?;
    let (stamped, _) = bir_print::pdf_output::finalize_native_pdf(&bytes, &expectation)
        .map_err(|error| format!("The native PDF did not validate: {error}"))?;
    Ok((stamped, width, height, pages.len()))
}

/// The native PDF bytes of the same committed-sheet fill the canvas draws.
fn native_pdf_for(form: &str, html: &str) -> Result<(Vec<u8>, f64, f64, usize), String> {
    let pages = native_pages_for(form, html)?;
    native_pdf_pages_for(form, html, &pages)
}

/// Encode one lane-C RGBA raster page as the PNG data URL GTK's draw-page fallback consumes.
/// vello_cpu returns premultiplied alpha; PNG carries straight alpha, so colour channels are
/// unpremultiplied here before encoding.
#[cfg(target_os = "linux")]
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
        width: f64::from(image.width_px) * 96.0 / image.dpi,
        height: f64::from(image.height_px) * 96.0 / image.dpi,
    })
}

/// The raster pages of the same committed-sheet fill the canvas and native PDF use.
/// This is lane C's raster painter, used by Linux printers that cannot accept the PDF.
#[cfg(target_os = "linux")]
fn native_raster_pages_for(pages: &[bir_sheet::PageOps]) -> Result<Vec<SheetImage>, String> {
    const RASTER_PRINT_DPI: f64 = 192.0;
    pages
        .iter()
        .map(|page| {
            bir_sheet::raster::rasterize_page(page, RASTER_PRINT_DPI)
                .map_err(|error| format!("The native raster page could not be painted: {error}"))
                .and_then(raster_png_image)
        })
        .collect()
}

// The forms with parser-oracle coverage: assembled at build time by `nsh/build.rs` from
// `nsh/canvas-forms/` in sorted order (one file per form, no shared edited line). Linux and
// Android draw the committed sheet for every committed form; macOS and Windows keep this
// parser-oracle canvas gate until their committed-canvas runs pass.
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

/// How much of a PDF's text a probe keeps. A form's field values can come after every label of its page in the text
/// (WebView2 writes them last), and the 2551Q's labels alone pass 3000 characters.
const PROBE_TEXT_CHARS: usize = 20_000;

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

/// The text of a PDF's pages read through each font's `ToUnicode` map: the strings its pages show, in order, a line per
/// text object. (WebView2's PDFs draw text in Type3 fonts whose maps lopdf's own text reader does not parse.)
#[cfg(not(target_os = "macos"))]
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
#[cfg(not(target_os = "macos"))]
#[derive(Default)]
struct UnicodeMap {
    width: usize,
    codes: HashMap<u32, String>,
}

#[cfg(not(target_os = "macos"))]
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

#[cfg(not(target_os = "macos"))]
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
#[cfg(not(target_os = "macos"))]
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

/// The PDF of `html` (the document of a preview), made by the platform's web engine.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn platform_pdf(_form: &str, html: &str, _root: PathBuf) -> Result<Vec<u8>, String> {
    mac::make_pdf(html)
}

#[cfg(all(windows, target_env = "msvc"))]
fn platform_pdf(form: &str, html: &str, root: PathBuf) -> Result<Vec<u8>, String> {
    windows_print::make_pdf(form, html, root)
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    all(windows, target_env = "msvc"),
    target_os = "linux",
    target_os = "android"
)))]
fn platform_pdf(_form: &str, _html: &str, _root: PathBuf) -> Result<Vec<u8>, String> {
    Err("Print and Save as PDF are available on macOS, Windows and Linux only for now.".to_owned())
}

/// The system print panel for the PDF at `path`: up when this returns.
#[cfg(target_os = "macos")]
fn platform_print(path: &Path, form: &str, request: PreviewRequest) -> Result<(), String> {
    mac::print_pdf(path, form, request)
}

/// The system print sheet (UIPrintInteractionController) for the PDF at `path`, until it is dismissed or finished.
#[cfg(target_os = "ios")]
fn platform_print(path: &Path, form: &str, request: PreviewRequest) -> Result<(), String> {
    let pdf = std::fs::read(path).map_err(|error| format!("Could not read the PDF: {error}"))?;
    ios_print::present(pdf, print_job_name(form), request)
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "ios",
    all(windows, target_env = "msvc"),
    target_os = "linux"
)))]
fn platform_print(_path: &Path, _form: &str, _request: PreviewRequest) -> Result<(), String> {
    Err("Print and Save as PDF are available on macOS, Windows and Linux only for now.".to_owned())
}

/// What Windows and Linux share: their web engine (WebView2, WebKitGTK) prints the sheet HTML itself, by one page rule,
/// from a job folder of its own, and the PDF it makes is checked to be one A4 page per sheet.
#[cfg(all(windows, target_env = "msvc"))]
mod engine_print {
    use std::path::PathBuf;

    use super::{PAPER_HEIGHT_PT, PAPER_WIDTH_PT};

    /// The document with the print style and the form-only document title last
    /// in its head. Browser-based print pipelines use that title as the spooler
    /// job name, so it is the form number only.
    pub(super) fn for_print(form: &str, html: &str) -> String {
        let html = without_html_titles(html);
        let injection = format!("<title>{}</title>", super::print_job_name(form));
        let html = bir_print::print_html::inject_print_css(&html);
        match html.rfind("</head>") {
            Some(at) => format!("{}{injection}{}", &html[..at], &html[at..]),
            None => format!("{injection}{html}"),
        }
    }

    /// Remove any document title already in the sheet. Browsers use the first
    /// title as the spooler job name; the form-only title added for printing
    /// must not lose to a taxpayer-bearing one.
    fn without_html_titles(html: &str) -> String {
        let lower = html.to_ascii_lowercase();
        let mut out = String::with_capacity(html.len());
        let mut at = 0;
        while let Some(relative) = lower[at..].find("<title") {
            let start = at + relative;
            let Some(open_end) = lower[start..].find('>').map(|end| start + end + 1) else {
                break;
            };
            let Some(close) = lower[open_end..].find("</title>").map(|end| open_end + end) else {
                break;
            };
            out.push_str(&html[at..start]);
            at = close + "</title>".len();
        }
        out.push_str(&html[at..]);
        out
    }

    /// A folder of this job's own in the private print workspace chosen on
    /// the engine thread, with the document written under a form-plus-random-id name.
    pub(super) fn job_folder_in(
        root: &std::path::Path,
        form: &str,
        html: &str,
    ) -> Result<(PathBuf, PathBuf), String> {
        let stem = super::artifact_stem(form);
        let folder = root.join(format!("job-{stem}"));
        super::private_dir(&folder)
            .map_err(|error| format!("Could not make the print folder: {error}"))?;
        bir_core::platform::mark_print_job_folder(&folder)
            .map_err(|error| format!("Could not mark the print folder: {error}"))?;
        let sheet = folder.join(super::sheet_file_name(&stem));
        let printed = for_print(form, html);
        super::write_private(&sheet, printed.as_bytes())
            .map_err(|error| format!("Could not write the sheet: {error}"))?;
        Ok((folder, sheet))
    }

    /// The PDF has one A4 page per sheet: what the printer gets and what the file holds are the same pages.
    pub(super) fn check_a4(bytes: &[u8], sheets: u32) -> Result<(), String> {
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
}

/// The Linux half: GTK printing on GTK's main thread. Print shows GTK's Unix print dialog over the preview window.
/// A printer that accepts PDF receives the committed sheet's native PDF file directly; one that does not receives
/// lane C's raster pages through GtkPrintOperation draw-page. The direct seams used by the proof binary choose the
/// same two paths without a dialog. Callers are worker threads (`blocking`), never the main thread, which would wait
/// on itself. A run without GTK (headless tests) answers with a sentence instead of waiting.
#[cfg(target_os = "linux")]
mod linux_print {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex, mpsc};
    use std::time::Duration;

    use gtk4::{self as gtk, glib, prelude::*};

    /// One print job at a time.
    static ONE: Mutex<()> = Mutex::new(());

    type Answer<T> = mpsc::Sender<Result<T, String>>;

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

    /// A4 portrait with no margins: the paper of the page rule.
    fn page_setup(width_pt: f64, height_pt: f64) -> gtk::PageSetup {
        let setup = gtk::PageSetup::new();
        let a4 = (width_pt - f64::from(super::PAPER_WIDTH_PT)).abs() < 0.5
            && (height_pt - f64::from(super::PAPER_HEIGHT_PT)).abs() < 0.5;
        let paper = if a4 {
            gtk::PaperSize::new(Some(gtk::PAPER_NAME_A4))
        } else {
            gtk::PaperSize::new_custom(
                "ebirforms-sheet",
                "Committed sheet",
                width_pt,
                height_pt,
                gtk::Unit::Points,
            )
        };
        setup.set_paper_size(&paper);
        setup.set_orientation(gtk::PageOrientation::Portrait);
        setup.set_top_margin(0.0, gtk::Unit::Points);
        setup.set_bottom_margin(0.0, gtk::Unit::Points);
        setup.set_left_margin(0.0, gtk::Unit::Points);
        setup.set_right_margin(0.0, gtk::Unit::Points);
        setup
    }

    /// The front window a print dialog belongs over: the active one, or the visible preview.
    fn front_window() -> Option<gtk::Window> {
        let windows = gtk::Window::list_toplevels();
        windows
            .iter()
            .filter_map(|w| w.clone().downcast::<gtk::Window>().ok())
            .find(|w| w.is_active())
            .or_else(|| {
                windows
                    .iter()
                    .filter_map(|w| w.clone().downcast::<gtk::Window>().ok())
                    .find(|w| w.is_visible())
            })
    }

    /// The PNG bytes of one preview picture (`SheetImage` is a data URI).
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

    /// A PNG as a cairo image surface. cairo's own PNG stream reader is behind a feature gtk4-rs does not enable;
    /// the PNGs here are small enough for one decode and conversion each.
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

    /// The preview pictures as cairo surfaces, in page order.
    fn raster_surfaces(
        images: &[super::SheetImage],
    ) -> Result<Vec<gtk::cairo::ImageSurface>, String> {
        images
            .iter()
            .map(|image| cairo_surface_from_png(&png_bytes(&image.src)?))
            .collect()
    }

    /// Prints the raster pages without another printer choice. `settings` and `setup` are the ones the person just
    /// accepted in the Unix print dialog, so this is the same print choice, not a second dialog.
    fn print_raster_pages(
        images: Vec<super::SheetImage>,
        settings: gtk::PrintSettings,
        setup: gtk::PageSetup,
        parent: Option<gtk::Window>,
        title: String,
    ) -> Result<(), String> {
        let surfaces = raster_surfaces(&images)?;
        if surfaces.is_empty() {
            return Err("The raster print pages are empty.".to_owned());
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
        operation
            .run(gtk::PrintOperationAction::Print, parent.as_ref())
            .map_err(|error| format!("The raster pages could not be printed: {error}"))?;
        if let Some(error) = paint_error.borrow_mut().take() {
            return Err(error);
        }
        Ok(())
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
            answer(
                print_raster_pages(
                    images,
                    settings,
                    page_setup(
                        f64::from(super::PAPER_WIDTH_PT),
                        f64::from(super::PAPER_HEIGHT_PT),
                    ),
                    None,
                    title,
                )
                .map(|_| true),
            );
        })
        .map(|_| ())
    }

    /// Prints the PDF at `path` through GTK's Unix print dialog. A printer that accepts PDF (including GTK's Print to
    /// File and a CUPS PDF queue) gets the file itself through GtkPrintJob, so vector text survives unchanged. Other
    /// printers get the raster pages in the same print choice, painted by draw-page. Those pages come from lane C's
    /// native raster painter, rendered only after the person chooses a printer that cannot take the PDF.
    type RasterFactory = Box<dyn FnOnce() -> Result<Vec<super::SheetImage>, String> + Send>;

    #[allow(deprecated)] // gtk4-rs gives PrintUnixDialog no non-deprecated response signal replacement.
    pub(super) fn print_pdf(
        path: PathBuf,
        width_pt: f64,
        height_pt: f64,
        form: &str,
        raster: RasterFactory,
    ) -> Result<bool, String> {
        let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let title = super::print_job_name(form);
        let raster = Arc::new(Mutex::new(Some(raster)));
        on_main(None, move |tx| {
            let answer = once(tx);
            let Some(parent) = front_window() else {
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
            let answer_once = answer.clone();
            dialog.connect_response(move |dialog, response| {
                if response != gtk::ResponseType::Ok {
                    dialog.close();
                    return answer_once(Ok(false));
                }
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
                let raster = raster.clone();
                dialog.close();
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
                    let raster = raster
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .take()
                        .ok_or_else(|| "The raster print pages were already used.".to_owned())
                        .and_then(|make| make())
                        .and_then(|images| {
                            if images.is_empty() {
                                Err("The raster print pages are empty.".to_owned())
                            } else {
                                Ok(images)
                            }
                        });
                    let result = raster.and_then(|images| {
                        print_raster_pages(images, settings, setup, Some(parent), title)
                    });
                    answer_once(result.map(|_| true));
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

/// The Windows half: WebView2 and the system print dialog, on a thread of its own. WebView2 wants a single-threaded COM
/// apartment with a message loop, which any thread can be, so each job runs on a fresh one with a hidden window that
/// hosts a hidden web view (its own profile folder inside the job's private print folder, so nsh's web views and the
/// shared temporary folder are never touched), waits for it, and ends. Callers are worker threads, never the main
/// thread and never the engine's.
#[cfg(all(windows, target_env = "msvc"))]
mod windows_print {
    use std::ffi::{OsString, c_void};
    use std::os::windows::ffi::OsStringExt;
    use std::path::{Path, PathBuf};
    use std::sync::{Mutex, mpsc};

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PRINT_COLLATION_COLLATED, COREWEBVIEW2_PRINT_COLLATION_UNCOLLATED,
        COREWEBVIEW2_PRINT_COLOR_MODE_COLOR, COREWEBVIEW2_PRINT_COLOR_MODE_GRAYSCALE,
        COREWEBVIEW2_PRINT_DUPLEX_DEFAULT, COREWEBVIEW2_PRINT_DUPLEX_ONE_SIDED,
        COREWEBVIEW2_PRINT_DUPLEX_TWO_SIDED_LONG_EDGE,
        COREWEBVIEW2_PRINT_DUPLEX_TWO_SIDED_SHORT_EDGE, COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT,
        COREWEBVIEW2_PRINT_STATUS_PRINTER_UNAVAILABLE, COREWEBVIEW2_PRINT_STATUS_SUCCEEDED,
        ICoreWebView2, ICoreWebView2_7, ICoreWebView2_16, ICoreWebView2Controller,
        ICoreWebView2Environment, ICoreWebView2Environment6, ICoreWebView2PrintSettings,
        ICoreWebView2PrintSettings2,
    };
    use webview2_com::{
        CreateCoreWebView2ControllerCompletedHandler,
        CreateCoreWebView2EnvironmentCompletedHandler, NavigationCompletedEventHandler,
        PrintCompletedHandler, PrintToPdfCompletedHandler, wait_with_pump,
    };
    use windows::Win32::Foundation::{GlobalFree, HGLOBAL, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        DEVMODEW, DMCOLLATE_TRUE, DMCOLOR_MONOCHROME, DMDUP_HORIZONTAL, DMDUP_SIMPLEX,
        DMDUP_VERTICAL,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::Controls::Dialogs::{
        DEVNAMES, PD_NOCURRENTPAGE, PD_NOSELECTION, PD_PAGENUMS, PD_RESULT_PRINT,
        PD_USEDEVMODECOPIESANDCOLLATE, PRINTDLGEXW, PRINTPAGERANGE, PrintDlgExW,
        START_PAGE_GENERAL,
    };
    use windows::Win32::UI::Shell::{
        Common::COMDLG_FILTERSPEC, FOS_FORCEFILESYSTEM, FileSaveDialog, IFileSaveDialog,
        IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows, GW_OWNER, GetClassNameW,
        GetForegroundWindow, GetWindow, GetWindowThreadProcessId, InternalGetWindowText,
        IsWindowVisible, RegisterClassW, WINDOW_EX_STYLE, WNDCLASSW, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::{HRESULT, HSTRING, Interface, PCWSTR, w};

    pub(super) use super::engine_print::check_a4;
    use super::engine_print::job_folder_in;
    use super::{PAPER_HEIGHT_PT, PAPER_WIDTH_PT, page_info, url_for};

    // The loader is linked statically, as nsh's Windows backend does (`WebView2LoaderStatic.lib`, which
    // webview2-com-sys ships and puts on the link path), so the app ships no `WebView2Loader.dll`.
    #[link(name = "WebView2LoaderStatic", kind = "static")]
    unsafe extern "system" {
        #[link_name = "CreateCoreWebView2EnvironmentWithOptions"]
        fn create_environment(
            browser_folder: PCWSTR,
            user_data_folder: PCWSTR,
            options: *mut c_void,
            handler: *mut c_void,
        ) -> HRESULT;
    }

    /// One print job at a time.
    static ONE: Mutex<()> = Mutex::new(());

    fn text(error: impl std::fmt::Display) -> String {
        error.to_string()
    }

    /// The WebView2 working profile of one print job, inside that job's private folder. Deleting the job folder
    /// after the print removes the profile, and the launch sweep of `previews/` covers a crash before that.
    pub(super) fn profile_folder_in(job_folder: &Path) -> PathBuf {
        job_folder.join("webview2-profile")
    }

    /// Removes a print-job folder. WebView2's browser processes can hold its profile open briefly after the hidden
    /// view closes, so the removal is retried before the launch sweep becomes the fallback for a crash or failure.
    fn remove_job_folder(folder: &Path) {
        remove_job_folder_with_retries(folder, 50, std::time::Duration::from_millis(100));
    }

    fn remove_job_folder_with_retries(folder: &Path, attempts: usize, pause: std::time::Duration) {
        for _ in 0..attempts {
            if !folder.exists() || std::fs::remove_dir_all(folder).is_ok() {
                return;
            }
            std::thread::sleep(pause);
        }
        if folder.exists()
            && let Err(error) = std::fs::remove_dir_all(folder)
        {
            warn_unremoved_job_folder(folder, &error);
        }
    }

    #[cfg(test)]
    pub(super) fn remove_job_folder_quick_for_test(folder: &Path) {
        remove_job_folder_with_retries(folder, 1, std::time::Duration::ZERO);
    }

    #[cfg(all(test, windows, target_env = "msvc"))]
    pub(super) struct HeldOpenFolder(windows_sys::Win32::Foundation::HANDLE);

    #[cfg(all(test, windows, target_env = "msvc"))]
    impl Drop for HeldOpenFolder {
        fn drop(&mut self) {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }

    /// Hold a directory open without the delete share, as WebView2's browser processes can hold its profile.
    #[cfg(all(test, windows, target_env = "msvc"))]
    pub(super) fn hold_folder_open_for_test(folder: &Path) -> HeldOpenFolder {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{GENERIC_READ, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_READ, FILE_SHARE_WRITE,
            OPEN_EXISTING,
        };
        let wide: Vec<u16> = folder.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(handle, INVALID_HANDLE_VALUE, "hold {}", folder.display());
        HeldOpenFolder(handle)
    }

    pub(super) fn warn_unremoved_job_folder(folder: &Path, error: &std::io::Error) {
        let file_name = folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "<print job folder>".to_owned());
        tracing::warn!(file_name = %bir_core::logging::submission_filename_for_log(&file_name), %error, "print job folder could not be removed; launch sweep will retry it");
    }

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
    pub(super) fn preview_owner(key: &str) -> isize {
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
        let owner = pick_preview_owner(
            foreground.as_ref(),
            &all.1,
            our_pid,
            key,
            crate::os_login::APP_WINDOW_TITLE,
        );
        if owner.is_none() {
            tracing::warn!(%key, "print preview save panel: no unique preview owner; opening unowned");
        }
        owner.unwrap_or(0)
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

    /// The PDF of `html`: WebView2's `PrintToPdf` of the document, A4 with no margins, one page per sheet, checked
    /// to be that (as the macOS capture is).
    pub(super) fn make_pdf(form: &str, html: &str, root: PathBuf) -> Result<Vec<u8>, String> {
        let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let expected = page_info(html).pages.max(1);
        let (folder, sheet) = job_folder_in(&root, form, html)?;
        let out = folder.join(format!("{}.pdf", super::artifact_stem(form)));
        let target = out.clone();
        let profile = profile_folder_in(&folder);
        let made = on_print_thread(profile, move |page| {
            page.load(&url_for(&sheet))?;
            let settings = page.settings()?;
            let web: ICoreWebView2_7 = page.web.cast().map_err(|_| {
                "This WebView2 cannot make PDFs; update the WebView2 Runtime.".to_owned()
            })?;
            let (tx, rx) = mpsc::channel();
            let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
                let _ = tx.send(result.is_ok() && ok);
                Ok(())
            }));
            // SAFETY: live objects of this thread; the handler is kept until it is called (the wait below).
            unsafe { web.PrintToPdf(&HSTRING::from(target.as_os_str()), &settings, &handler) }
                .map_err(text)?;
            if wait_with_pump(rx).map_err(text)? {
                Ok(())
            } else {
                Err("WebView2 could not make the PDF.".to_owned())
            }
        });
        let bytes = made.and_then(|()| {
            std::fs::read(&out).map_err(|error| format!("Could not read the PDF: {error}"))
        });
        remove_job_folder(&folder);
        let bytes = bytes?;
        check_a4(&bytes, expected)?;
        Ok(bytes)
    }

    /// Prints `html`: the system print dialog (printer, copies, pages, sides, colour), then WebView2 prints the
    /// document there by the same page rule as the PDF. Resolves once the job is with the printer, or when the
    /// person cancels the dialog; rejects with a sentence.
    pub(super) fn print_document(form: &str, html: &str, root: PathBuf) -> Result<bool, String> {
        let _one = ONE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let pages = page_info(html).pages.max(1);
        let (folder, sheet) = job_folder_in(&root, form, html)?;
        // The front window owns the dialog (the preview, which asked).
        // SAFETY: plain queries.
        let owner = unsafe { GetForegroundWindow() };
        let owner = owner.0 as isize;
        let profile = profile_folder_in(&folder);
        let printed = on_print_thread(profile, move |page| {
            let owner = if owner == 0 {
                page.window
            } else {
                HWND(owner as *mut c_void)
            };
            let Some(choice) = choose_printer(owner, pages)? else {
                return Ok(false);
            };
            page.load(&url_for(&sheet))?;
            let settings = page.settings()?;
            choice.apply(&settings)?;
            let web: ICoreWebView2_16 = page.web.cast().map_err(|_| {
                "This WebView2 cannot print; update the WebView2 Runtime.".to_owned()
            })?;
            let (tx, rx) = mpsc::channel();
            let handler = PrintCompletedHandler::create(Box::new(move |result, status| {
                let _ = tx.send(result.map(|()| status));
                Ok(())
            }));
            // SAFETY: live objects of this thread; the handler is kept until it is called (the wait below).
            unsafe { web.Print(&settings, &handler) }.map_err(text)?;
            match wait_with_pump(rx).map_err(text)?.map_err(text)? {
                status if status == COREWEBVIEW2_PRINT_STATUS_SUCCEEDED => Ok(true),
                status if status == COREWEBVIEW2_PRINT_STATUS_PRINTER_UNAVAILABLE => {
                    Err(format!("The printer {} is not available.", choice.printer))
                }
                _ => Err("The document could not be printed.".to_owned()),
            }
        });
        remove_job_folder(&folder);
        printed
    }

    /// What the person chose in the print dialog.
    struct Choice {
        printer: String,
        copies: i32,
        collate: bool,
        /// `"1-2,4"`, or empty for every page.
        ranges: String,
        duplex: Option<i16>,
        mono: bool,
    }

    impl Choice {
        fn apply(&self, settings: &ICoreWebView2PrintSettings) -> Result<(), String> {
            let settings: ICoreWebView2PrintSettings2 = settings.cast().map_err(|_| {
                "This WebView2 cannot print; update the WebView2 Runtime.".to_owned()
            })?;
            // SAFETY: setters of a live settings object.
            unsafe {
                settings
                    .SetPrinterName(&HSTRING::from(&self.printer))
                    .map_err(text)?;
                settings.SetCopies(self.copies.max(1)).map_err(text)?;
                settings
                    .SetCollation(if self.collate {
                        COREWEBVIEW2_PRINT_COLLATION_COLLATED
                    } else {
                        COREWEBVIEW2_PRINT_COLLATION_UNCOLLATED
                    })
                    .map_err(text)?;
                if !self.ranges.is_empty() {
                    settings
                        .SetPageRanges(&HSTRING::from(&self.ranges))
                        .map_err(text)?;
                }
                let duplex = match self.duplex {
                    Some(d) if d == DMDUP_SIMPLEX.0 => COREWEBVIEW2_PRINT_DUPLEX_ONE_SIDED,
                    Some(d) if d == DMDUP_VERTICAL.0 => {
                        COREWEBVIEW2_PRINT_DUPLEX_TWO_SIDED_LONG_EDGE
                    }
                    Some(d) if d == DMDUP_HORIZONTAL.0 => {
                        COREWEBVIEW2_PRINT_DUPLEX_TWO_SIDED_SHORT_EDGE
                    }
                    _ => COREWEBVIEW2_PRINT_DUPLEX_DEFAULT,
                };
                settings.SetDuplex(duplex).map_err(text)?;
                settings
                    .SetColorMode(if self.mono {
                        COREWEBVIEW2_PRINT_COLOR_MODE_GRAYSCALE
                    } else {
                        COREWEBVIEW2_PRINT_COLOR_MODE_COLOR
                    })
                    .map_err(text)?;
            }
            Ok(())
        }
    }

    /// The system print dialog over `owner`, for a document of `pages` pages. `None` when the person cancels.
    fn choose_printer(owner: HWND, pages: u32) -> Result<Option<Choice>, String> {
        let mut ranges = [PRINTPAGERANGE {
            nFromPage: 1,
            nToPage: pages,
        }; 32];
        let mut dialog = PRINTDLGEXW {
            lStructSize: std::mem::size_of::<PRINTDLGEXW>() as u32,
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
        // are read and freed below.
        unsafe { PrintDlgExW(&mut dialog) }
            .map_err(|error| format!("The print dialog could not open: {error}"))?;
        let devmode = dialog.hDevMode;
        let devnames = dialog.hDevNames;
        let choice = if dialog.dwResultAction == PD_RESULT_PRINT {
            // SAFETY: the handles the dialog returned, locked while read.
            let printer = unsafe { device_name(devnames) };
            let (copies, collate, duplex, mono) = unsafe { device_mode(devmode) };
            let ranges = if dialog.Flags.contains(PD_PAGENUMS) {
                ranges[..dialog.nPageRanges as usize]
                    .iter()
                    .map(|r| {
                        if r.nFromPage == r.nToPage {
                            r.nFromPage.to_string()
                        } else {
                            format!("{}-{}", r.nFromPage, r.nToPage)
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            } else {
                String::new()
            };
            Some(Choice {
                printer,
                copies,
                collate,
                ranges,
                duplex,
                mono,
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

    /// The printer's name in a DEVNAMES block.
    unsafe fn device_name(handle: HGLOBAL) -> String {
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

    /// Copies, collation, sides and colour from a DEVMODE block.
    unsafe fn device_mode(handle: HGLOBAL) -> (i32, bool, Option<i16>, bool) {
        // SAFETY: a DEVMODEW block from the dialog, read while locked.
        unsafe {
            let mode = GlobalLock(handle) as *const DEVMODEW;
            if mode.is_null() {
                return (1, true, None, false);
            }
            let mode = &*mode;
            let printer = mode.Anonymous1.Anonymous1;
            let read = (
                i32::from(printer.dmCopies),
                mode.dmCollate == DMCOLLATE_TRUE,
                Some(mode.dmDuplex.0 as i16),
                mode.dmColor == DMCOLOR_MONOCHROME,
            );
            let _ = GlobalUnlock(handle);
            read
        }
    }

    /// A hidden web view on a hidden window, on the print thread.
    struct Page {
        window: HWND,
        environment: ICoreWebView2Environment,
        controller: ICoreWebView2Controller,
        web: ICoreWebView2,
    }

    impl Page {
        fn open(profile: &Path) -> Result<Page, String> {
            let window = hidden_window()?;
            let opened = Self::web_view(window, profile);
            if opened.is_err() {
                // SAFETY: the window this thread made.
                unsafe {
                    let _ = DestroyWindow(window);
                }
            }
            opened
        }

        fn web_view(window: HWND, profile: &Path) -> Result<Page, String> {
            let folder = HSTRING::from(profile.as_os_str());
            let (tx, rx) = mpsc::channel();
            let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |result, environment| {
                    let _ = tx.send(result.ok().and(environment));
                    Ok(())
                },
            ));
            // SAFETY: valid strings; the handler is an owned COM object kept until the loader calls it (the wait below).
            unsafe {
                create_environment(
                    PCWSTR::null(),
                    PCWSTR(folder.as_ptr()),
                    std::ptr::null_mut(),
                    handler.as_raw(),
                )
            }
            .ok()
            .map_err(|error| format!("WebView2 is not available on this computer: {error}"))?;
            let environment = wait_with_pump(rx)
                .map_err(text)?
                .ok_or("WebView2 is not available on this computer.".to_owned())?;
            let (tx, rx) = mpsc::channel();
            let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                move |result, controller| {
                    let _ = tx.send(result.map(|()| controller));
                    Ok(())
                },
            ));
            // SAFETY: a live environment and this thread's window; the handler is kept until it is called.
            unsafe { environment.CreateCoreWebView2Controller(window, &handler) }.map_err(text)?;
            let controller = wait_with_pump(rx)
                .map_err(text)?
                .map_err(|error| format!("WebView2 could not open a web view: {error}"))?
                .ok_or("WebView2 could not open a web view.".to_owned())?;
            // SAFETY: a live controller.
            let web = unsafe {
                let _ = controller.SetBounds(RECT {
                    left: 0,
                    top: 0,
                    right: 794,
                    bottom: 1123,
                });
                controller.CoreWebView2()
            }
            .map_err(text)?;
            Ok(Page {
                window,
                environment,
                controller,
                web,
            })
        }

        /// Loads `url` and waits until it has loaded.
        fn load(&self, url: &str) -> Result<(), String> {
            let (tx, rx) = mpsc::channel();
            let handler = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let mut ok = windows::core::BOOL(0);
                if let Some(args) = args {
                    // SAFETY: the event's live arguments.
                    unsafe {
                        let _ = args.IsSuccess(&mut ok);
                    }
                }
                let _ = tx.send(ok.as_bool());
                Ok(())
            }));
            let mut token = 0i64;
            // SAFETY: a live web view of this thread; the handler is removed once it has answered.
            unsafe {
                self.web
                    .add_NavigationCompleted(&handler, &mut token)
                    .map_err(text)?;
                self.web.Navigate(&HSTRING::from(url)).map_err(text)?;
            }
            let loaded = wait_with_pump(rx).map_err(text)?;
            // SAFETY: the token of the handler added above.
            unsafe {
                let _ = self.web.remove_NavigationCompleted(token);
            }
            if loaded {
                Ok(())
            } else {
                Err("The sheet did not load.".to_owned())
            }
        }

        /// The page rule: A4 portrait, no margins, no scaling, backgrounds, no header or footer.
        fn settings(&self) -> Result<ICoreWebView2PrintSettings, String> {
            let environment: ICoreWebView2Environment6 = self.environment.cast().map_err(|_| {
                "This WebView2 cannot print; update the WebView2 Runtime.".to_owned()
            })?;
            // SAFETY: a live environment, and setters of the settings object it made.
            unsafe {
                let settings = environment.CreatePrintSettings().map_err(text)?;
                settings
                    .SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_PORTRAIT)
                    .map_err(text)?;
                settings
                    .SetPageWidth(f64::from(PAPER_WIDTH_PT) / 72.0)
                    .map_err(text)?;
                settings
                    .SetPageHeight(f64::from(PAPER_HEIGHT_PT) / 72.0)
                    .map_err(text)?;
                settings.SetMarginTop(0.0).map_err(text)?;
                settings.SetMarginBottom(0.0).map_err(text)?;
                settings.SetMarginLeft(0.0).map_err(text)?;
                settings.SetMarginRight(0.0).map_err(text)?;
                settings.SetScaleFactor(1.0).map_err(text)?;
                settings.SetShouldPrintBackgrounds(true).map_err(text)?;
                settings
                    .SetShouldPrintHeaderAndFooter(false)
                    .map_err(text)?;
                Ok(settings)
            }
        }

        fn close(self) {
            // SAFETY: the controller and window this thread made, closed once.
            unsafe {
                let _ = self.controller.Close();
                let _ = DestroyWindow(self.window);
            }
        }
    }

    unsafe extern "system" fn window_proc(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: the default handling of a message for a window of this class.
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    /// A window that is never shown, to host the web view.
    fn hidden_window() -> Result<HWND, String> {
        // SAFETY: registering a class (again is harmless) and making a window of it on this thread.
        unsafe {
            let instance = GetModuleHandleW(None).map_err(text)?;
            let class = w!("EbirformsPrintHost");
            let _ = RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            });
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("eBIRForms print"),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                794,
                1123,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .map_err(|error| format!("Could not make the print window: {error}"))
        }
    }

    /// Runs `job` with a hidden web view on a thread of its own (a single-threaded apartment, as WebView2 needs) and
    /// waits for it.
    fn on_print_thread(
        profile: PathBuf,
        job: impl FnOnce(&Page) -> Result<(), String> + Send + 'static,
    ) -> Result<(), String> {
        std::thread::Builder::new()
            .name("print".into())
            .spawn(move || {
                // SAFETY: this thread's own apartment, ended below.
                if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
                    return Err("Could not start printing (COM).".to_owned());
                }
                let result = Page::open(&profile).and_then(|page| {
                    let done = job(&page);
                    page.close();
                    done
                });
                // SAFETY: the apartment begun above.
                unsafe { CoUninitialize() };
                result
            })
            .map_err(|error| format!("Could not start printing: {error}"))?
            .join()
            .map_err(|_| "Printing stopped unexpectedly.".to_owned())?
    }

    /// Whether this process runs in session 0 (a service, or a remote shell such as SSH), which has no desktop:
    /// WebView2 cannot host a web view there (`0x80070578`, an invalid window handle). The app's own windows never
    /// run there.
    #[cfg(test)]
    pub(super) fn in_session_zero() -> bool {
        use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
        let mut session = 0u32;
        // SAFETY: asks for this process's own session.
        unsafe { ProcessIdToSessionId(std::process::id(), &mut session) }.is_ok() && session == 0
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

/// The iOS print sheet: UIKit's UIPrintInteractionController with the preview's PDF (the PDF the `mac` half's hidden
/// WKWebView makes, as on macOS) as its printing item, so the system shows its own page previews, printer choice and
/// copies. UIKit is linked by the NSH host; its classes are looked up at run time.
#[cfg(target_os = "ios")]
mod ios_print {
    use std::sync::mpsc;

    use block2::RcBlock;
    use dispatch2::DispatchQueue;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSData, NSString};

    /// `UIPrintInfoOutputGeneral`: text and graphics.
    const OUTPUT_GENERAL: isize = 0;

    /// Presents the print sheet for `pdf` on the main thread; returns once it closes (or could not come up).
    pub(super) fn present(
        pdf: Vec<u8>,
        title: String,
        request: super::PreviewRequest,
    ) -> Result<(), String> {
        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        let shown_id = request.id.clone();
        DispatchQueue::main().exec_async(move || {
            // SAFETY: UIKit's documented API, on the main thread. The completion block runs on the main thread once,
            // when the sheet is dismissed.
            let answer = unsafe {
                (|| {
                    request.check()?;
                    let class = AnyClass::get(c"UIPrintInteractionController")
                        .ok_or("UIKit printing is missing.")?;
                    let available: Bool = msg_send![class, isPrintingAvailable];
                    if !available.as_bool() {
                        return Err("Printing is not available on this device.".to_owned());
                    }
                    let controller: Option<Retained<AnyObject>> =
                        msg_send![class, sharedPrintController];
                    let controller = controller.ok_or("UIKit gave no print controller.")?;
                    let info_class =
                        AnyClass::get(c"UIPrintInfo").ok_or("UIPrintInfo is missing.")?;
                    let info: Retained<AnyObject> = msg_send![info_class, printInfo];
                    let _: () = msg_send![&info, setOutputType: OUTPUT_GENERAL];
                    let name = NSString::from_str(&title);
                    let _: () = msg_send![&info, setJobName: &*name];
                    let _: () = msg_send![&controller, setPrintInfo: &*info];
                    let data = NSData::with_bytes(&pdf);
                    let _: () = msg_send![&controller, setPrintingItem: &*data];
                    let finished = tx.clone();
                    let clear_id = shown_id.clone();
                    let done = RcBlock::new(
                        move |_: *mut AnyObject, completed: Bool, error: *mut AnyObject| {
                            super::clear_native_shown(&clear_id);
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
                            let _ = finished.send(error.map_or(Ok(()), Err));
                        },
                    );
                    request.check()?;
                    let shown: Bool =
                        msg_send![&controller, presentAnimated: true, completionHandler: &*done];
                    if shown.as_bool() {
                        super::mark_native_shown(&shown_id);
                        Ok(())
                    } else {
                        Err("The print sheet could not open.".to_owned())
                    }
                })()
            };
            if let Err(error) = answer {
                let _ = tx.send(Err(error));
            }
        });
        rx.recv()
            .map_err(|_| "The print sheet closed without a result.".to_owned())?
    }

    /// Dismisses the shared print controller's sheet, if it is up; returns at once.
    pub(super) fn dismiss() {
        DispatchQueue::main().exec_async(|| {
            // SAFETY: UIKit's documented API, on the main thread; dismissing a controller that shows nothing does nothing.
            unsafe {
                let Some(class) = AnyClass::get(c"UIPrintInteractionController") else {
                    return;
                };
                let controller: Option<Retained<AnyObject>> =
                    msg_send![class, sharedPrintController];
                if let Some(controller) = controller {
                    let _: () = msg_send![&controller, dismissAnimated: true];
                }
            }
        });
    }
}

/// The macOS half: WebKit and PDFKit through objc2, on the main thread (every AppKit call is posted to the main
/// queue and waited for; callers are worker threads, never the main thread and never the engine's).
#[cfg(any(target_os = "macos", target_os = "ios"))]
mod mac {
    use std::cell::RefCell;
    #[cfg(target_os = "macos")]
    use std::path::Path;
    use std::sync::{Mutex, mpsc};
    use std::time::{Duration, Instant};

    use block2::RcBlock;
    use dispatch2::DispatchQueue;
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    #[cfg(target_os = "ios")]
    use objc2_core_foundation::{CGPoint as NSPoint, CGRect as NSRect, CGSize as NSSize};
    use objc2_foundation::{NSData, NSString, NSURL};
    #[cfg(target_os = "macos")]
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    use super::{
        CSS_PER_PT, PAPER_HEIGHT_PT, PAPER_WIDTH_PT, assemble_pdf, capture_size, for_capture,
    };

    #[link(name = "WebKit", kind = "framework")]
    unsafe extern "C" {}
    #[cfg(target_os = "macos")]
    #[link(name = "PDFKit", kind = "framework")]
    unsafe extern "C" {}

    thread_local! {
        /// The hidden web view of the capture running on the main thread.
        static WEB: RefCell<Option<Retained<AnyObject>>> = const { RefCell::new(None) };
    }

    /// One capture at a time (the hidden web view is shared).
    static CAPTURE: Mutex<()> = Mutex::new(());

    /// The PDF of `html`: a hidden WKWebView loads it, `createPDF` captures each A4 sheet as one page, bir-print
    /// normalizes the pages from CSS pixels to points and merges them.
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
                let web: Retained<AnyObject> = msg_send![class, new];
                let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(width, height));
                let _: () = msg_send![&web, setFrame: frame];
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
        let (capture_width, capture_height) = capture_size();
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
                            NSPoint::new(0.0, (height * index as f64).round()),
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
    #[cfg(target_os = "macos")]
    pub(super) fn print_operation(
        path: &str,
        job_name: &str,
    ) -> Result<Retained<AnyObject>, String> {
        // SAFETY: AppKit's and PDFKit's documented API.
        unsafe {
            let document_class = AnyClass::get(c"PDFDocument").ok_or("PDFKit is missing.")?;
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let alloc: objc2::rc::Allocated<AnyObject> = msg_send![document_class, alloc];
            let document: Option<Retained<AnyObject>> = msg_send![alloc, initWithURL: &*url];
            let document = document.ok_or("The PDF did not open.")?;
            let info_class = AnyClass::get(c"NSPrintInfo").ok_or("AppKit has no NSPrintInfo.")?;
            let info: Retained<AnyObject> = msg_send![info_class, new];
            let paper = NSSize::new(f64::from(PAPER_WIDTH_PT), f64::from(PAPER_HEIGHT_PT));
            let _: () = msg_send![&info, setPaperSize: paper];
            let _: () = msg_send![&info, setTopMargin: 0.0f64];
            let _: () = msg_send![&info, setBottomMargin: 0.0f64];
            let _: () = msg_send![&info, setLeftMargin: 0.0f64];
            let _: () = msg_send![&info, setRightMargin: 0.0f64];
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

    /// The system print panel for the PDF at `path`: A4, no scaling, as a sheet of the key window (a panel of
    /// its own when no window is key). Returns once the panel is up.
    #[cfg(target_os = "macos")]
    pub(super) fn print_pdf(
        path: &Path,
        form: &str,
        request: super::PreviewRequest,
    ) -> Result<(), String> {
        let path = path.display().to_string();
        let job_name = super::print_job_name(form);
        let (tx, rx) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            // SAFETY: AppKit's documented API, on the main thread.
            let answer = unsafe {
                (|| -> Result<(), String> {
                    request.check()?;
                    let operation = print_operation(&path, &job_name)?;
                    let app_class =
                        AnyClass::get(c"NSApplication").ok_or("AppKit has no NSApplication.")?;
                    let app: Retained<AnyObject> = msg_send![app_class, sharedApplication];
                    let key: Option<Retained<AnyObject>> = msg_send![&app, keyWindow];
                    let window = match key {
                        Some(window) => Some(window),
                        None => msg_send![&app, mainWindow],
                    };
                    request.check()?;
                    match window {
                        Some(window) => {
                            let none: *const AnyObject = std::ptr::null();
                            let _: () = msg_send![
                                &operation,
                                runOperationModalForWindow: &*window,
                                delegate: none,
                                didRunSelector: Option::<objc2::runtime::Sel>::None,
                                contextInfo: std::ptr::null_mut::<std::ffi::c_void>()
                            ];
                        }
                        None => {
                            let _: Bool = msg_send![&operation, runOperation];
                        }
                    }
                    Ok(())
                })()
            };
            let _ = tx.send(answer);
        });
        rx.recv_timeout(Duration::from_secs(10)).unwrap_or(Ok(()))
    }

    /// The text of the PDF at `path` as PDFKit reads it; empty when it cannot.
    #[cfg(target_os = "macos")]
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
/// recipe sets it), where it stands in for the save panel; anywhere else the person is asked.
fn save_target(test_environment: bool, given: Option<&str>) -> Option<PathBuf> {
    given
        .filter(|path| test_environment && !path.is_empty())
        .map(PathBuf::from)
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

/// The PDF of the document `key` shows now, its title and its folder (the document is the one the window has: edits
/// are applied as they come, in order).
async fn pdf_with<F: Future<Output = Result<Vec<u8>, String>>>(
    key: &str,
    render: impl FnOnce(String, String) -> F,
) -> Result<(Vec<u8>, String, PathBuf, PreviewRequest), String> {
    let (html, title, dir, request, form) = STATE
        .with(|state| {
            let state = state.borrow();
            let open = state.previews.get(key)?;
            Some((
                open.html.clone(),
                open.title.clone(),
                open.dir.clone(),
                open.request.clone(),
                open.form.clone(),
            ))
        })
        .ok_or("The preview is closed.")?;
    let pdf = render(html, form).await?;
    request.check()?;
    Ok((pdf, title, dir, request))
}

async fn pdf_of(key: &str) -> Result<(Vec<u8>, String, PathBuf, PreviewRequest), String> {
    pdf_with(key, |html, form| async move {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            blocking(move || native_pdf_for(&form, &html))
                .await
                .map_err(|error| error.to_string())?
                .map(|(bytes, _, _, _)| bytes)
        }
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        {
            let print_root = print_work_dir();
            blocking(move || platform_pdf(&form, &html, print_root))
                .await
                .map_err(|error| error.to_string())?
        }
    })
    .await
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

    /// Whether this exact native-preview request's system print sheet is up (iOS; false elsewhere). The sheet itself
    /// is UIKit's, outside the app's semantic tree, so this is how the host knows the preview really opened.
    pub fn native_shown(request_id: String) -> bool {
        native_shown(&request_id)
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

    /// Prints this exact native-preview request, refusing a late event from a previous session.
    pub async fn print_request(key: String, request_id: String) -> Result<(), String> {
        if !Self::current(key.clone(), request_id) {
            return Err("The preview is closed or was replaced.".to_owned());
        }
        Self::print(key).await.map(|_| ())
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

    /// Opens Android's system print preview for the retained sheet snapshot.
    pub async fn open_native(key: String, title: String, request_id: String) -> Result<(), String> {
        if !Self::current(key.clone(), request_id) {
            return Err("The preview is closed or was replaced.".to_owned());
        }
        #[cfg(target_os = "android")]
        {
            let generation = crate::print_android::generation();
            let (html, _, _, form) =
                snapshot(&key).ok_or("The print preview is no longer available.")?;
            let request =
                preview_request(&key).ok_or("The print preview is no longer available.")?;
            let pdf_form = form.clone();
            let (pdf, width, height, page_count) =
                blocking(move || native_pdf_for(&pdf_form, &html))
                    .await
                    .map_err(|error| error.to_string())??;
            // PrintManager.print's job name is this string. It must be the
            // form number only; no window or sheet title is a print name.
            let _ = title;
            crate::print_android::preview(
                pdf,
                width,
                height,
                page_count,
                print_job_name(&form),
                generation,
                request,
            )
            .await
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = (key, title);
            Err("Native system preview is available on Android only.".to_owned())
        }
    }

    /// Takes down the system print sheet if one is up (iOS; elsewhere nothing): a lock or sign-out must not leave a
    /// taxpayer's return on screen.
    pub fn dismiss_native() {
        #[cfg(target_os = "ios")]
        ios_print::dismiss();
    }

    /// Whether this system draws the preview's sheets itself, as pictures (Windows: on the CPU, see
    /// `sheets.rs`), in place of a web view showing the sheet's page (macOS). Linux and Android use
    /// the committed-sheet canvas instead.
    pub fn draws_sheets() -> bool {
        cfg!(windows)
    }

    /// The sheets of `key`'s document parsed for the legacy HTML-oracle canvas. macOS and Windows
    /// use it until their committed-canvas runs pass; Linux and Android use `sheet_ops` instead.
    /// A form outside the parser-oracle gate comes back with no sheets, as does a document the
    /// legacy canvas cannot draw whole.
    pub async fn sheet_doc(key: String) -> Result<SheetDocument, String> {
        let (html, _, _, form) = snapshot(&key).ok_or("The preview is closed.")?;
        blocking(move || sheet_document_for(&form, &html))
            .await
            .map_err(|error| {
                tracing::warn!("the preview's document for the canvases failed: {error}");
                error.to_string()
            })
    }

    /// The sheets of `key`'s document as pictures, one per printed page, where [`Print::draws_sheets`] says so. Asked
    /// again after every change of the document: only the sheets that changed are drawn again.
    pub async fn sheets(key: String) -> Result<Vec<SheetImage>, String> {
        let (html, _, _, _) = snapshot(&key).ok_or("The preview is closed.")?;
        #[cfg(windows)]
        {
            blocking(move || crate::sheets::images(&key, &html))
                .await
                .map_err(|error| error.to_string())?
        }
        #[cfg(not(windows))]
        {
            let _ = html;
            Err("This system does not draw the sheet preview as pictures.".to_owned())
        }
    }

    /// The sheets of `key` as committed-sheet `PageOps`: the single data geometry path every system draws.
    /// Values are the interim HTML-oracle fill until lane A replaces `attach_html_values`.
    pub async fn sheet_ops(key: String) -> Result<SheetOpsDocument, String> {
        let (html, _, _, form) = snapshot(&key).ok_or("The preview is closed.")?;
        blocking(move || sheet_ops_document_for(&form, &html))
            .await
            .map_err(|error| error.to_string())?
    }

    /// The document of `key` as it is now: the page a web view starts with when the preview opened before its
    /// newest edit. Linux and Android keep this only in memory; Windows and macOS use it for their current preview paths.
    pub fn sheet_page(key: String) -> Result<String, String> {
        snapshot(&key)
            .map(|(html, ..)| html)
            .ok_or_else(|| "The preview is closed.".to_owned())
    }

    /// Prints the preview of `key`. macOS: makes the PDF of its document, then shows the system print panel (A4, no
    /// scaling) as a sheet of the front window, and resolves once the panel is up. Windows: shows the system print
    /// dialog, then prints the document by the PDF's page rule, and resolves once the job is with the printer (or the
    /// dialog was cancelled). iOS: makes the same PDF, then shows the system print sheet with its page previews, and
    /// resolves once the sheet is dismissed or finished. The answer is `false` when the system says the person
    /// cancelled, `true` when the job or panel finished; systems without a cancel result answer `true`. Rejects with a sentence.
    pub async fn print(key: String) -> Result<bool, String> {
        logged("Print", print_now(key).await)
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
        tracing::warn!("{what}: the person stopped waiting for it to finish");
    }

    /// What the PDF at `path` holds: pages, size, bytes of drawing, and (macOS) the text the system reads in it.
    /// A probe for tests and checks; release builds do not expose arbitrary file reads to the UI.
    #[cfg(any(test, debug_assertions))]
    pub fn inspect_pdf(path: String) -> Result<PdfProbe, String> {
        probe_pdf(Path::new(&path))
    }
}

/// [`Print::print`]'s work.
async fn print_now(key: String) -> Result<bool, String> {
    #[cfg(all(windows, target_env = "msvc"))]
    {
        let form = key.clone();
        let print_root = print_work_dir();
        let (html, _, _, _) = snapshot(&key).ok_or("The preview is closed.")?;
        blocking(move || windows_print::print_document(&form, &html, print_root))
            .await
            .map_err(|error| error.to_string())?
    }
    #[cfg(target_os = "linux")]
    {
        let (html, _, _, sheet_form) = snapshot(&key).ok_or("The preview is closed.")?;
        let request = preview_request(&key).ok_or("The preview is closed.")?;
        let job_dir = print_work_dir().join(artifact_stem(&sheet_form));
        let _cleanup = PrintJobDir(job_dir.clone());
        let form = sheet_form.clone();
        let pages_form = sheet_form.clone();
        let pages_html = html.clone();
        let pages = blocking(move || native_pages_for(&pages_form, &pages_html))
            .await
            .map_err(|error| error.to_string())??;
        let pdf_form = sheet_form.clone();
        let pdf_html = html.clone();
        let pdf_pages = pages.clone();
        let (pdf, width, height, _page_count) =
            blocking(move || native_pdf_pages_for(&pdf_form, &pdf_html, &pdf_pages))
                .await
                .map_err(|error| error.to_string())??;
        let path = write_pdf(&job_dir, &sheet_form, &pdf)
            .map_err(|error| format!("Could not write the PDF: {error}"))?;
        request.check()?;
        let raster = Box::new(move || native_raster_pages_for(&pages));
        blocking(move || linux_print::print_pdf(path, width, height, &form, raster))
            .await
            .map_err(|error| error.to_string())?
    }
    #[cfg(not(any(all(windows, target_env = "msvc"), target_os = "linux")))]
    {
        let (pdf, _title, dir, request) = pdf_of(&key).await?;
        let path = write_pdf(&dir, &key, &pdf)
            .map_err(|error| format!("Could not write the PDF: {error}"))?;
        let form = key.clone();
        blocking(move || platform_print(&path, &form, request))
            .await
            .map_err(|error| error.to_string())?
            .map(|()| true)
    }
}

/// [`Print::save_pdf`]'s work.
async fn save_pdf_now(key: String, test_path: Option<String>) -> Result<Option<String>, String> {
    let (pdf, title, _, request) = pdf_of(&key).await?;
    let target = match save_target(crate::door::test_environment(), test_path.as_deref()) {
        Some(path) => path,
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
                let owner = windows_print::preview_owner(&key);
                blocking(move || windows_print::save_path_owned(dialog, owner))
                    .await
                    .map_err(|error| error.to_string())?
            };
            #[cfg(not(all(windows, target_env = "msvc")))]
            let picked = nsh_core::prelude::pick_save_path(dialog).await;
            match picked {
                Ok(Some(path)) => with_pdf_extension(path),
                Ok(None) => return Ok(None),
                Err(error) => return Err(format!("The save panel could not open: {error}")),
            }
        }
    };
    request.check()?;
    std::fs::write(&target, &pdf).map_err(|error| format!("Could not save the PDF: {error}"))?;
    Ok(Some(target.display().to_string()))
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
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    /// A filled sheet as the host functions hand it over: a Folio form of two pages, prepared and made static.
    fn sheet_doc(fields: &[&str]) -> String {
        sheet_doc_with(fields, |_, input| input)
    }

    /// A real frozen sheet filled through the oracle path, then prepared and staticized exactly as
    /// today's print preview is. Lane A replaces the value source; the geometry oracle never changes.
    fn oracle_sheet(slug: &str, fields: &[(&str, &str)]) -> String {
        let fields = fields
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        let html =
            bir_print::frozen_html::filled_document(slug, &fields).expect("filled frozen sheet");
        bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            slug, &html, true,
        ))
    }

    /// The sheet of `fields`, each value's input where `place` puts it on the first page.
    fn sheet_doc_with(fields: &[&str], place: impl Fn(usize, String) -> String) -> String {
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

    /// A key no other test uses (every test thread has its own state, but the folders are shared).
    fn key() -> String {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        format!(
            "T{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        )
    }

    /// Hears events.
    #[derive(Default)]
    struct Recorder {
        events: RefCell<Vec<PrintEvent>>,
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

    // The page rule ----------------------------------------------------------------------------------------------

    #[test]
    fn committed_sheet_ops_carry_paint_ops_the_fill_and_form_guide_cells() {
        let html = oracle_sheet("2307-2018", &[("frm2307:txtPayeeName", "JUANA SANTOS")]);
        let doc = sheet_ops_document_for("2307", &html).expect("committed sheet ops");
        assert_eq!(doc.form, "2307");
        assert_eq!(doc.pages.len(), 1);
        let page = &doc.pages[0];
        assert!((page.width - bir_sheet::PAPER_WIDTH_PT).abs() < 0.01);
        assert!((page.height - bir_sheet::PAPER_HEIGHT_PT).abs() < 0.01);
        assert!(
            page.ops
                .iter()
                .any(|op| op.kind == "rect" || op.kind == "path")
        );
        assert!(
            page.ops
                .iter()
                .any(|op| op.kind == "text" && op.text == "JUANA SANTOS")
        );
        assert!(
            page.cells
                .iter()
                .any(|cell| cell.id == "p1c17" && cell.writer_key == "frm2307:txtPayeeName")
        );
        assert!(page.cells.iter().all(|cell| {
            cell.x >= -0.01
                && cell.y >= -0.01
                && cell.x + cell.w <= page.width + 0.01
                && cell.y + cell.h <= page.height + 0.01
        }));
    }

    #[test]
    fn attach_html_values_refuses_a_field_with_no_committed_slot() {
        let html = oracle_sheet("2307-2018", &[("frm2307:txtPayeeName", "JUANA SANTOS")]);
        let data = bir_sheet::embedded_sheet("2307-2018").expect("embedded sheet");
        let mut filled = bir_sheet::FilledSheet::empty(&data);
        let cell = filled.papers[0].pages[0]
            .cells
            .iter_mut()
            .find(|cell| cell.cell.id == "p1c17")
            .expect("payee cell");
        cell.cell.inputs.clear();
        cell.cell.comb_slots.clear();
        let parsed = crate::sheetdoc::parse_with_writers(&html, &Default::default());
        let error = attach_html_values(&mut filled, parsed).expect_err("missing slot refuses");
        assert!(error.contains("no input or comb slot"), "{error}");
    }

    #[test]
    fn attach_html_values_refuses_a_field_on_a_missing_committed_page() {
        let html = oracle_sheet("2307-2018", &[("frm2307:txtPayeeName", "JUANA SANTOS")]);
        let data = bir_sheet::embedded_sheet("2307-2018").expect("embedded sheet");
        let mut filled = bir_sheet::FilledSheet::empty(&data);
        filled.papers[0].pages.clear();
        let parsed = crate::sheetdoc::parse_with_writers(&html, &Default::default());
        let error = attach_html_values(&mut filled, parsed).expect_err("missing page refuses");
        assert!(error.contains("has no such page"), "{error}");
    }

    fn narrow_rules_inside(page: &bir_sheet::FilledPage, rect: [f64; 4]) -> usize {
        let [bl, bt, br, bb] = rect;
        page.rules
            .iter()
            .filter(|rule| {
                let bir_sheet::RuleData::Rect(rule) = rule else {
                    return false;
                };
                rule.x > bl + 1.2
                    && rule.x + rule.w < br - 1.2
                    && rule.w < (br - bl) * 0.5
                    && rule.y + rule.h > bt
                    && rule.y < bb
            })
            .count()
    }

    #[test]
    fn attach_html_values_uses_an_overflow_owner_and_strips_its_comb_separators() {
        let html = oracle_sheet(
            "1601c-2018",
            &[("frm1601c:txtTax14", "12345678901234.00")],
        );
        assert!(
            html.contains("data-overflow-of=\"p1c56\""),
            "the 1601C amount fixture must exercise the generated overflow rectangle path"
        );
        let parsed = crate::sheetdoc::parse_with_writers(&html, &Default::default());
        let rect = parsed
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.pages)
            .flat_map(|page| &page.fields)
            .find(|field| field.id == "p1c56")
            .and_then(|field| field.overflow_rect_box)
            .expect("the overflow rectangle carries its sheet box");
        let blank_rect = parsed
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.pages)
            .flat_map(|page| &page.overflow_rects)
            .copied()
            .find(|rect| (rect[1] - 319.37).abs() < 1.0)
            .expect("the blank column mate keeps its overflow rectangle");

        let data = bir_sheet::embedded_sheet("1601c-2018").expect("embedded sheet");
        let mut filled = bir_sheet::FilledSheet::empty(&data);
        let before = narrow_rules_inside(&filled.papers[0].pages[0], rect);
        let blank_before = narrow_rules_inside(&filled.papers[0].pages[0], blank_rect);
        assert!(before > 10, "the fixture must start with comb separators");
        assert!(blank_before > 10, "the blank row must start with comb separators");
        let caption_dots_before = filled.papers[0].pages[0]
            .captions
            .iter()
            .filter(|caption| {
                caption.text.trim() == "●"
                    && caption.x > rect[0]
                    && caption.x < rect[2]
                    && caption.y > rect[1]
                    && caption.y < rect[3]
            })
            .count();
        assert!(caption_dots_before > 0, "the fixture must start with a decimal dot");

        let (attached, expected) =
            attach_html_values(&mut filled, parsed).expect("overflow owner attaches");
        assert_eq!((attached, expected), (1, 1));
        let page = &filled.papers[0].pages[0];
        assert_eq!(
            narrow_rules_inside(page, rect),
            0,
            "the overflow rectangle must not leave comb separators under its whole value"
        );
        assert_eq!(
            narrow_rules_inside(page, blank_rect),
            0,
            "a blank row converted with the column must not keep its comb separators either"
        );
        assert!(
            page.rules.iter().any(|rule| {
                let bir_sheet::RuleData::Rect(rule) = rule else {
                    return false;
                };
                rule.w > 500.0 && rule.h < 1.0 && rule.y > rect[1] && rule.y < rect[3] + 1.0
            }),
            "the sheet's horizontal grid rules must survive the separator strip"
        );
        assert!(
            !page.captions.iter().any(|caption| {
                caption.text.trim() == "●"
                    && caption.x > rect[0]
                    && caption.x < rect[2]
                    && caption.y > rect[1]
                    && caption.y < rect[3]
            }),
            "the preprinted decimal dot inside the overflow box must be stripped"
        );
        let cell = page
            .cells
            .iter()
            .find(|cell| cell.cell.id == "p1c56")
            .expect("the owning comb cell");
        assert!(
            cell.runs.iter().any(|run| run.input_id.as_deref() == Some("p1c56")
                && run.slot_index.is_none()
                && run.text.text.contains("12,345,678,901,234")),
            "the whole amount attaches to its owning cell, not to one digit slot"
        );
    }

    #[test]
    fn sheet_ops_strip_an_amount_overflow_rectangle_before_its_value() {
        let html = oracle_sheet(
            "1601c-2018",
            &[("frm1601c:txtTax14", "12345678901234.00")],
        );
        let rect = crate::sheetdoc::parse_with_writers(&html, &Default::default())
            .sheets
            .iter()
            .flat_map(|sheet| &sheet.pages)
            .flat_map(|page| &page.fields)
            .find(|field| field.id == "p1c56")
            .and_then(|field| field.overflow_rect_box)
            .expect("the overflow rectangle carries its sheet box");
        let doc = sheet_ops_document_for("1601C", &html).expect("committed sheet ops");
        let page = &doc.pages[0];
        let value_at = page
            .ops
            .iter()
            .position(|op| op.kind == "text" && op.text.contains("12,345,678,901,234"))
            .expect("the amount value is drawn");
        let separators_before_value: Vec<_> = page
            .ops
            .iter()
            .take(value_at)
            .filter(|op| {
                op.kind == "rect"
                    && op.x > rect[0] + 1.2
                    && op.x + op.w < rect[2] - 1.2
                    && op.w < (rect[2] - rect[0]) * 0.5
                    && !(op.y + op.h <= rect[1] - 1.5 || op.y >= rect[3] + 2.5)
            })
            .collect();
        assert!(
            separators_before_value.is_empty(),
            "no digit divider may be painted before the whole overflow amount: {separators_before_value:?}"
        );
    }

    #[test]
    fn the_pdf_expectation_uses_the_revision_and_the_print_document_hash() {
        let one = oracle_sheet("2307-2018", &[("frm2307:txtPayeeName", "JUANA SANTOS")]);
        let two = oracle_sheet("2307-2018", &[("frm2307:txtPayeeName", "MARIA CLARA")]);
        let first = print_pdf_expectation(&one, "2307", 1, 595.28, 841.89).expect("expectation");
        let second = print_pdf_expectation(&two, "2307", 1, 595.28, 841.89).expect("expectation");
        assert_eq!(first.revision, "2018");
        assert_eq!(first.envelope_hash.len(), 64);
        assert_ne!(first.envelope_hash, "0".repeat(64));
        assert_ne!(
            first.envelope_hash, second.envelope_hash,
            "the evidence hash binds the exact filled print document"
        );
        let expected = sha2::Sha256::digest(one.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert_eq!(first.envelope_hash, expected);
    }

    #[test]
    fn the_print_job_dir_is_removed_on_drop() {
        let folder = tempfile::tempdir().expect("temp");
        let path = folder.path().join("job");
        std::fs::create_dir(&path).expect("job dir");
        std::fs::write(path.join("print.pdf"), b"%PDF").expect("pdf");
        {
            let _cleanup = PrintJobDir(path.clone());
        }
        assert!(
            !path.exists(),
            "the taxpayer PDF's job folder must not survive the print path"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn print_now_removes_the_job_folder_when_the_dialog_cannot_open() {
        let folder = tempfile::tempdir().expect("temp");
        let _recorder = host(folder.path());
        let key = key();
        let html = oracle_sheet("2307-2018", &[("frm2307:txtPayeeName", "JUANA SANTOS")]);
        let source = folder.path().join("source.html");
        std::fs::write(&source, html).expect("source");
        request(source, "BIR Form 2307".to_owned(), key.clone(), "2307");
        let work = print_work_dir();
        std::fs::create_dir_all(&work).expect("print work dir");
        let mut before: Vec<_> = std::fs::read_dir(&work)
            .expect("read print work dir")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        before.sort();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("test runtime");
        let error = runtime
            .block_on(print_now(key.clone()))
            .expect_err("a test process has no preview window for GTK's dialog");
        assert!(
            error.contains("window") || error.contains("display") || error.contains("GTK"),
            "unexpected print error: {error}"
        );
        let mut after: Vec<_> = std::fs::read_dir(&work)
            .expect("read print work dir")
            .map(|entry| entry.expect("entry").file_name())
            .collect();
        after.sort();
        assert_eq!(after, before, "the failed print left its job folder behind");
        forget(&key);
    }

    #[test]
    fn committed_sheet_ops_refuse_running_html_the_data_does_not_carry() {
        let html = oracle_sheet("2307-2018", &[]).replacen(
            "<div class=\"page",
            "<div class=\"test-send-warning\">Test send: not filed.</div><div class=\"page",
            1,
        );
        let error = sheet_ops_document_for("2307", &html).expect_err("running HTML refuses");
        assert!(error.contains("does not carry yet"), "{error}");
    }

    #[test]
    fn every_committed_sheet_lays_out_a4_page_ops() {
        let slugs = bir_sheet::embedded_slugs();
        assert_eq!(slugs.len(), 44, "the committed corpus is the 44 forms");
        for slug in slugs {
            let data =
                bir_sheet::embedded_sheet(slug).unwrap_or_else(|error| panic!("{slug}: {error}"));
            let filled = bir_sheet::FilledSheet::empty(&data);
            let pages =
                bir_sheet::layout(&filled).unwrap_or_else(|error| panic!("{slug}: {error}"));
            assert!(!pages.is_empty(), "{slug} has no pages");
            for page in &pages {
                assert_eq!(
                    page.size_pt,
                    [bir_sheet::PAPER_WIDTH_PT, bir_sheet::PAPER_HEIGHT_PT],
                    "{slug}"
                );
                assert!(!page.ops.is_empty(), "{slug} has a blank page");
            }
        }
    }

    #[test]
    fn the_native_pdf_is_a4_and_pdf_output_validates_it() {
        let html = oracle_sheet("2307-2018", &[("frm2307:txtPayeeName", "JUANA SANTOS")]);
        let (pdf, width, height, page_count) = native_pdf_for("2307", &html).expect("native PDF");
        assert_eq!(page_count, 1);
        assert!((width - bir_sheet::PAPER_WIDTH_PT).abs() < 0.01);
        assert!((height - bir_sheet::PAPER_HEIGHT_PT).abs() < 0.01);
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("native.pdf");
        std::fs::write(&path, &pdf).unwrap();
        let probe = probe_pdf(&path).expect("probe");
        assert_eq!(probe.pages, 1, "{probe:?}");
        assert!(
            (probe.width_pt - bir_sheet::PAPER_WIDTH_PT).abs() < 0.01,
            "{probe:?}"
        );
        assert!(
            (probe.height_pt - bir_sheet::PAPER_HEIGHT_PT).abs() < 0.01,
            "{probe:?}"
        );
        assert!(probe.content_bytes > 0, "blank pages: {probe:?}");
        assert!(
            probe.text.contains("JUANA SANTOS"),
            "the native PDF carries the fill as selectable text: {probe:?}"
        );
    }

    /// Windows: WebView2 makes the PDF of a real sheet document (two Folio form pages scaled onto A4 papers): one A4
    /// page per sheet, with drawing on them.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_makes_the_pdf_one_a4_page_per_sheet() {
        if windows_print::in_session_zero() {
            eprintln!("session 0 has no desktop for WebView2: run this test in a desktop session");
            return;
        }
        let html = sheet_doc(&["Juana Santos", "000-123-453-00000"]);
        let folder = tempfile::tempdir().expect("temp");
        let shared_temp = tempfile::tempdir().expect("shared temp");
        let temp = shared_temp.path().to_str().unwrap().to_owned();
        let pdf = bir_core::test_env::with_vars_scoped(
            [("TEMP", Some(temp.as_str())), ("TMP", Some(temp.as_str()))],
            || platform_pdf("2551Q", &html, folder.path().join("print")),
        )
        .expect("the PDF");
        assert!(
            !shared_temp.path().join("ebirforms-print-webview2").exists(),
            "the print browser writes no profile in the shared temporary folder"
        );
        let path = folder.path().join("preview.pdf");
        std::fs::write(&path, &pdf).expect("write");
        let probe = probe_pdf(&path).expect("probe");
        assert_eq!(probe.pages, page_info(&html).pages, "{probe:?}");
        assert!(
            (probe.width_pt - 595.28).abs() < 1.5 && (probe.height_pt - 841.89).abs() < 1.5,
            "{probe:?}"
        );
        assert!(probe.content_bytes > 0, "blank pages: {probe:?}");
        assert!(
            probe.text.contains("Juana Santos"),
            "the form's text: {probe:?}"
        );
    }

    /// Windows: a PDF that is not one A4 page per sheet is refused, as the macOS capture refuses one.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_refuses_a_pdf_that_is_not_one_a4_page_per_sheet() {
        let not_a4 = captured_page("x");
        assert!(
            windows_print::check_a4(&not_a4, 1).is_err(),
            "a CSS-pixel page is not A4"
        );
        let two = assemble_pdf(&[captured_page("a"), captured_page("b")]).expect("two A4 pages");
        assert_eq!(windows_print::check_a4(&two, 2), Ok(()));
        let why = windows_print::check_a4(&two, 3).expect_err("three sheets, two pages");
        assert!(why.contains("2 pages for 3 sheets"), "{why}");
    }

    /// Windows: the sweep of stale preview folders can tell a running process from a gone one.
    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn windows_tells_a_running_process_from_a_gone_one() {
        assert!(process_alive(std::process::id()));
        // Windows process ids are multiples of four: this one never names a process.
        assert!(!process_alive(4_000_001));
    }

    /// The ToUnicode maps WebView2 writes for its Type3 fonts (one-byte codes, single codes and ranges) read back.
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
        let info = page_info(&sheet_doc(&["x"]));
        assert_eq!(info.paper, "A4");
        assert_eq!(info.paper_width, 595.28);
        assert_eq!(info.sheet, "Folio");
        assert_eq!(info.pages, 2);
        // min((595.28 - 20) / 612, (841.89 - 20) / 936) = 0.8782: the height decides.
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

    // The document ------------------------------------------------------------------------------------------------

    #[test]
    fn the_field_texts_come_out_of_the_shape() {
        let a = parse_doc(&sheet_doc(&["Juana", "Santos"]));
        let b = parse_doc(&sheet_doc(&["Maria", ""]));
        assert_eq!(a.texts, vec!["Juana", "Santos"]);
        assert_eq!(b.texts, vec!["Maria", ""]);
        assert_eq!(a.shape, b.shape, "two fills of one sheet have one shape");
        let c = parse_doc(&sheet_doc(&["Juana", "Santos", "extra"]));
        assert_ne!(a.shape, c.shape, "another field is another shape");
        assert!(!a.shape.contains("Juana"));
        assert!(a.body.contains("Juana") && a.body.contains("page-2"));
    }

    #[test]
    fn an_escaped_text_stays_escaped() {
        let doc = parse_doc(&sheet_doc(&["A&amp;B"]));
        assert_eq!(doc.texts, vec!["A&amp;B"]);
        assert!(patch_script(&doc.texts, 3).contains("A&amp;B"));
    }

    #[test]
    fn the_patch_script_sets_every_box_and_marks_the_revision() {
        let script = patch_script(&["a".to_owned(), "\"q\"".to_owned()], 7);
        assert!(script.contains("span.fs"));
        assert!(script.ends_with("([\"a\",\"\\\"q\\\"\"],7);"), "{script}");
        let body = body_script("<div class=\"sheet\">\"x\"</div>", 2);
        assert!(body.contains("document.body.innerHTML=h"));
        assert!(
            body.ends_with("(\"<div class=\\\"sheet\\\">\\\"x\\\"</div>\",2);"),
            "{body}"
        );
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

    /// Repeated Print presses reuse the one PDF path inside the preview's already random private folder instead
    /// of leaving one random PDF copy per press until the window closes.
    #[test]
    fn repeated_prints_reuse_one_private_pdf_path() {
        let scratch = tempfile::tempdir().unwrap();
        let folder = scratch.path().join("2551Q-deadbeefcafebabe");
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
        // Not on Windows: a backslash is part of a name, and a path is not rewritten.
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
            std::fs::write(folder.join(SHEET), "x").unwrap();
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
                sheet_doc(&["Juana"]),
                "2551Q",
            )
            .unwrap();
        assert_eq!(mode_of(&root), 0o700, "the folder of the run");
        let preview_dir = state.previews["2551Q"].dir.clone();
        let sheet = state.previews["2551Q"].sheet.clone();
        if writes_preview_sheet_file() {
            assert_eq!(mode_of(&preview_dir), 0o700, "the folder of the preview");
            assert_eq!(mode_of(&sheet), 0o600, "the sheet");
        } else {
            assert!(!sheet.exists(), "no sheet.html is written");
        }
        state.update("2551Q", sheet_doc(&["Santos"]));
        if writes_preview_sheet_file() {
            assert_eq!(mode_of(&sheet), 0o600, "the sheet rewritten by an edit");
        }
        let pdf = write_pdf(&preview_dir, "2551Q", b"%PDF-1.4").unwrap();
        assert_eq!(mode_of(&preview_dir), 0o700, "the folder of the preview");
        let pdf_name = pdf.file_name().unwrap().to_string_lossy();
        assert!(
            pdf_name.starts_with("2551Q-") && pdf_name.ends_with(".pdf"),
            "{pdf_name}"
        );
        assert!(pdf.parent() == Some(preview_dir.as_path()));
        assert_eq!(mode_of(&pdf), 0o600, "the PDF Print writes");
        // A folder left at the predictable name by someone else's umask is made private; a link there is refused.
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
        assert!(
            State::new(link.clone())
                .request("2551Q", "t".to_owned(), sheet_doc(&["a"]), "2551Q")
                .is_err()
        );
    }

    /// A listener that starts before the door names a scratch database must
    /// still put the first artifact beside that database, never in the real
    /// installed app's folder.
    #[test]
    fn the_live_preview_root_is_chosen_when_the_first_artifact_is_written() {
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        bir_core::db::set_database_path_override(Some(database));
        let mut state = State::new(PathBuf::new());
        state
            .request("2551Q", "t".to_owned(), sheet_doc(&["a"]), "2551Q")
            .unwrap();
        let sheet = state.previews["2551Q"].sheet.clone();
        assert!(
            sheet.starts_with(scratch.path().join("room").join("previews").join("print")),
            "{sheet:?}"
        );
        bir_core::db::set_database_path_override(None);
        state.close_all();
    }

    #[test]
    fn preview_and_pdf_file_names_use_the_form_and_a_random_id_never_the_taxpayer() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("previews").join("print");
        let mut state = State::new(root.clone());
        state
            .request(
                "2551Q",
                "BIR Form 2551Q — Juana Santos".to_owned(),
                sheet_doc(&["Juana Santos"]),
                "2551Q",
            )
            .unwrap();
        let entries: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        if writes_preview_sheet_file() {
            assert_eq!(entries.len(), 1);
        } else {
            assert!(
                entries.is_empty(),
                "no preview artifact directory is written"
            );
        }
        let preview_dir = state.previews["2551Q"].dir.clone();
        let dir_name = preview_dir.file_name().unwrap().to_string_lossy();
        assert!(dir_name.starts_with("2551Q-"), "{dir_name}");
        assert_ne!(dir_name, "2551Q");
        assert!(!dir_name.contains("Juana"), "{dir_name}");
        if writes_preview_sheet_file() {
            let sheets: Vec<_> = std::fs::read_dir(&preview_dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            assert_eq!(sheets.len(), 1);
            assert!(sheets[0].starts_with("2551Q-"), "{}", sheets[0]);
            assert!(sheets[0].ends_with("-sheet.html"), "{}", sheets[0]);
            assert!(!sheets[0].contains("Juana"), "{}", sheets[0]);
        } else {
            assert!(!preview_dir.exists(), "no sheet.html directory is written");
        }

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

    #[cfg(all(windows, target_env = "msvc"))]
    #[test]
    fn print_job_files_live_under_previews_and_use_the_form_and_a_random_id() {
        assert_eq!(
            print_work_dir()
                .parent()
                .and_then(|path| path.file_name())
                .unwrap(),
            "previews"
        );
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("previews").join("print");
        let titled = sheet_doc(&["Juana Santos"]).replace(
            "<head>",
            "<head><title>BIR Form 2551Q — Juana Santos 00012345300000</title>",
        );
        let (folder, sheet) = engine_print::job_folder_in(&root, "2551Q", &titled).unwrap();
        let folder_name = folder.file_name().unwrap().to_string_lossy();
        assert!(folder_name.starts_with("job-2551Q-"), "{folder_name}");
        let sheet_name = sheet.file_name().unwrap().to_string_lossy();
        assert!(sheet_name.starts_with("2551Q-"), "{sheet_name}");
        assert!(sheet_name.ends_with("-sheet.html"), "{sheet_name}");
        assert!(!sheet_name.contains("Juana"), "{sheet_name}");
        let owner = std::fs::read_to_string(folder.join(".ebirforms-print-job")).unwrap();
        assert_eq!(owner, format!("ebirforms-print-job-v1\n{folder_name}\n"));
        let printed = std::fs::read_to_string(&sheet).unwrap();
        assert!(
            printed.contains("<title>2551Q</title>"),
            "browser print job names use the form only"
        );
        assert!(
            printed.contains(bir_print::print_html::PRINT_CSS),
            "the print document uses the shared browser-print stylesheet"
        );
        assert!(
            printed.find(bir_print::print_html::PRINT_CSS).unwrap()
                < printed.find("<title>2551Q</title>").unwrap(),
            "the print stylesheet stays ahead of the form-only job title"
        );
        assert!(
            !printed.contains("<title>BIR Form 2551Q"),
            "a taxpayer-bearing sheet title does not reach the print document"
        );
        assert_eq!(printed.matches("<title>").count(), 1);
        #[cfg(unix)]
        {
            assert_eq!(mode_of(&folder), 0o700, "the print-job folder is private");
            assert_eq!(mode_of(&sheet), 0o600, "the print-job sheet is private");
        }
        #[cfg(all(windows, target_env = "msvc"))]
        {
            let profile = windows_print::profile_folder_in(&folder);
            assert_eq!(profile.parent(), Some(folder.as_path()));
            assert!(profile.starts_with(&root), "{profile:?}");
            std::fs::create_dir_all(&profile).unwrap();
            std::fs::write(profile.join("history"), "x").unwrap();
            std::fs::remove_dir_all(&folder).unwrap();
            assert!(
                !profile.exists(),
                "removing the job removes the browser profile"
            );
        }
        #[cfg(not(all(windows, target_env = "msvc")))]
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn quitting_deletes_every_preview_folder() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("root");
        let mut state = State::new(root.clone());
        state
            .request("2551Q", "t".to_owned(), sheet_doc(&["a"]), "2551Q")
            .unwrap();
        state
            .request("1601C", "t".to_owned(), sheet_doc(&["a"]), "2551Q")
            .unwrap();
        let pdf_dir = state.previews["1601C"].dir.clone();
        write_pdf(&pdf_dir, "1601C", b"%PDF").unwrap();
        state.close_all();
        assert!(
            !root.exists(),
            "the run's folder, every preview and PDF in it"
        );
        assert!(state.previews.is_empty());
        // The hook's thread state too, through what the door's shutdown calls.
        let _recorder = host(folder.path());
        let key = key();
        request(
            sheet_file(folder.path(), &["a"]),
            "t".to_owned(),
            key.clone(),
            "2551Q",
        );
        if writes_preview_sheet_file() {
            assert!(
                std::fs::read_dir(folder.path()).unwrap().next().is_some(),
                "the preview artifact folder exists"
            );
        } else {
            assert!(folder.path().exists(), "the preview root exists");
        }
        remove_all();
        assert!(!has_live(&key));
        assert!(!folder.path().exists(), "the thread's folder is gone");
    }

    #[test]
    fn the_hook_deletes_the_source_sheet_once_it_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let recorder = host(&folder.path().join("previews"));
        let key = key();
        let source = sheet_file(folder.path(), &["Juana", ""]);
        request(source.clone(), "BIR Form".to_owned(), key.clone(), "2551Q");
        assert!(
            !source.exists(),
            "the filled return is not left in the previews folder"
        );
        assert_eq!(kinds(&recorder), vec![PrintEventKind::Open]);
        // With no host listening the file is not kept either.
        STATE.with(|state| state.borrow_mut().backend = None);
        let unread = sheet_file(folder.path(), &["b"]);
        request(unread.clone(), "t".to_owned(), key.clone(), "2551Q");
        assert!(!unread.exists());
        forget(&key);
    }

    #[test]
    fn the_sheet_is_written_whole_and_replaced_whole() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("deep").join(SHEET);
        write_atomic(&path, "one").unwrap();
        write_atomic(&path, "two").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            names,
            vec![std::ffi::OsString::from(SHEET)],
            "no half-written file is left"
        );
    }

    // The previews ------------------------------------------------------------------------------------------------

    #[test]
    fn a_pdf_in_flight_never_survives_a_session_change_or_same_form_replacement() {
        for session_change in [false, true] {
            let folder = tempfile::tempdir().unwrap();
            STATE.with(|state| {
                *state.borrow_mut() = State::new(folder.path().to_path_buf());
                state
                    .borrow_mut()
                    .request("2551Q", "Old taxpayer".into(), sheet_doc(&["old"]), "2551Q")
                    .unwrap();
            });
            futures::executor::block_on(async {
                let (send, receive) = futures::channel::oneshot::channel();
                let mut pending = Box::pin(pdf_with("2551Q", |html, _form| async move {
                    assert!(html.contains("old"));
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
                        .request("2551Q", "New taxpayer".into(), sheet_doc(&["new"]), "2551Q")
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
                let (pdf, title, _, current) = pdf_with("2551Q", |_, _| async { Ok(vec![4]) })
                    .await
                    .unwrap();
                assert_eq!(pdf, vec![4]);
                assert_eq!(title, "New taxpayer");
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
                    .request("2551Q", "t".into(), sheet_doc(&["x"]), "2551Q")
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

    #[test]
    fn a_request_writes_the_sheet_and_opens_the_window_once() {
        let folder = tempfile::tempdir().unwrap();
        let mut state = State::new(folder.path().to_path_buf());
        let html = sheet_doc(&["Juana"]);
        let events = state
            .request(
                "2551Q",
                "BIR Form 2551Q \u{2014} Juana".to_owned(),
                html.clone(),
                "2551Q",
            )
            .unwrap();
        assert_eq!(events.len(), 1);
        let open = &events[0];
        assert_eq!(
            (open.kind, open.key.as_str(), open.revision, open.pages),
            (PrintEventKind::Open, "2551Q", 1, 2)
        );
        assert_eq!((open.paper.as_str(), open.sheet.as_str()), ("A4", "Folio"));
        assert_eq!(open.paper_width, 595.28);
        let file = state.previews["2551Q"].sheet.clone();
        if writes_preview_sheet_file() {
            assert_eq!(open.url, url_for(&file));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), html);
            assert_eq!(open.html, html);
        } else {
            assert!(open.url.is_empty(), "no preview file URL without a file");
            assert!(!file.exists(), "no sheet.html is written");
            assert!(
                open.html.is_empty(),
                "the open event carries no taxpayer HTML"
            );
        }
        assert!(open.script.is_empty() && open.message.is_none());
    }

    #[test]
    fn asking_again_refreshes_in_place_with_a_patch_or_a_new_body() {
        let folder = tempfile::tempdir().unwrap();
        let mut state = State::new(folder.path().to_path_buf());
        state
            .request("2551Q", "t".to_owned(), sheet_doc(&["Juana", ""]), "2551Q")
            .unwrap();
        let same = state
            .request(
                "2551Q",
                "t2".to_owned(),
                sheet_doc(&["Juana", "Santos"]),
                "2551Q",
            )
            .unwrap();
        assert_eq!(
            same.iter().map(|e| e.kind).collect::<Vec<_>>(),
            vec![PrintEventKind::Open, PrintEventKind::Update]
        );
        assert_eq!((same[0].revision, same[0].title.as_str()), (2, "t2"));
        if writes_preview_sheet_file() {
            assert!(
                same[1].script.contains("span.fs") && same[1].script.contains("Santos"),
                "{}",
                same[1].script
            );
        } else {
            assert!(
                same[1].script.is_empty(),
                "the committed-canvas preview carries no executable value patch"
            );
        }
        let other = state
            .request(
                "2551Q",
                "t2".to_owned(),
                sheet_doc(&["Juana", "Santos", "More"]),
                "2551Q",
            )
            .unwrap();
        if writes_preview_sheet_file() {
            assert!(
                other[1].script.contains("document.body.innerHTML"),
                "a new shape replaces the body"
            );
        } else {
            assert!(other[1].script.is_empty());
        }
        assert_eq!(other[1].revision, 3);
    }

    #[test]
    fn an_edit_patches_the_open_preview_and_writes_the_new_document() {
        let folder = tempfile::tempdir().unwrap();
        let mut state = State::new(folder.path().to_path_buf());
        state
            .request("2551Q", "t".to_owned(), sheet_doc(&["a", ""]), "2551Q")
            .unwrap();
        let events = state.update("2551Q", sheet_doc(&["a", "typed"]));
        assert_eq!(events.len(), 1);
        assert_eq!(
            (events[0].kind, events[0].revision),
            (PrintEventKind::Update, 2)
        );
        if writes_preview_sheet_file() {
            assert!(
                events[0].script.contains("\"typed\""),
                "{}",
                events[0].script
            );
        } else {
            assert!(events[0].script.is_empty());
        }
        if writes_preview_sheet_file() {
            let on_disk = std::fs::read_to_string(&state.previews["2551Q"].sheet).unwrap();
            assert_eq!(
                parse_doc(&on_disk).texts,
                vec!["a", "typed"],
                "the file holds what the window shows"
            );
        } else {
            assert!(
                !state.previews["2551Q"].sheet.exists(),
                "no sheet.html is written"
            );
            assert_eq!(
                parse_doc(&state.previews["2551Q"].html).texts,
                vec!["a", "typed"],
                "the in-memory document holds what the window shows"
            );
        }
    }

    #[test]
    fn a_failed_or_unchanged_fill_changes_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let mut state = State::new(folder.path().to_path_buf());
        let html = sheet_doc(&["a"]);
        state
            .request("2551Q", "t".to_owned(), html.clone(), "2551Q")
            .unwrap();
        assert!(
            state.update("2551Q", String::new()).is_empty(),
            "an empty fill is a failed fill"
        );
        assert!(
            state.update("2551Q", html).is_empty(),
            "the same document is no news"
        );
        assert_eq!(state.previews["2551Q"].revision, 1);
        assert!(
            state.update("1601C", sheet_doc(&["x"])).is_empty(),
            "no window for another form"
        );
    }

    #[test]
    fn closing_deletes_the_files() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("root");
        let mut state = State::new(root.clone());
        state
            .request("2551Q", "t".to_owned(), sheet_doc(&["a"]), "2551Q")
            .unwrap();
        state
            .request("1601C", "t".to_owned(), sheet_doc(&["a"]), "2551Q")
            .unwrap();
        let first_dir = state.previews["2551Q"].dir.clone();
        let second_dir = state.previews["1601C"].dir.clone();
        state.close("2551Q");
        if writes_preview_sheet_file() {
            assert!(!first_dir.exists() && second_dir.exists());
        } else {
            assert!(
                !first_dir.exists() && !second_dir.exists(),
                "no preview files were written"
            );
            assert!(root.exists(), "the still-open preview keeps the run folder");
        }
        state.close("1601C");
        assert!(!root.exists(), "the last one takes the folder");
        state.close("1601C");
    }

    // What the hooks do ------------------------------------------------------------------------------------------

    /// A thread's state with a recorder as its host and its folders in a temp folder.
    fn host(folder: &Path) -> Rc<Recorder> {
        STATE.with(|state| state.borrow_mut().root = folder.to_path_buf());
        let recorder = Rc::new(Recorder::default());
        install(recorder.clone());
        recorder
    }

    fn sheet_file(folder: &Path, fields: &[&str]) -> PathBuf {
        let path = folder.join(format!("bir-{}-preview.html", fields.join("-")));
        std::fs::write(&path, sheet_doc(fields)).unwrap();
        path
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_hooks_open_one_preview_and_follow_edits() {
        let folder = tempfile::tempdir().unwrap();
        let recorder = host(folder.path());
        let key = key();
        assert!(!has_live(&key));
        request(
            sheet_file(folder.path(), &["a", ""]),
            "BIR Form".to_owned(),
            key.clone(),
            "2551Q",
        );
        assert!(has_live(&key));
        assert_eq!(kinds(&recorder), vec![PrintEventKind::Open]);

        let fill = sheet_doc(&["a", "typed"]);
        live_update(&key, Box::new(move || fill), Instant::now());
        assert_eq!(
            kinds(&recorder),
            vec![PrintEventKind::Open, PrintEventKind::Update]
        );
        if writes_preview_sheet_file() {
            assert!(recorder.events.borrow()[1].script.contains("typed"));
        } else {
            assert!(recorder.events.borrow()[1].script.is_empty());
        }

        // Another form has no window: nothing to follow.
        live_update("other", Box::new(|| sheet_doc(&["x"])), Instant::now());
        assert_eq!(recorder.events.borrow().len(), 2);

        // Pressing the button again refreshes and focuses (an Open and an Update, no second window of ours).
        request(
            sheet_file(folder.path(), &["b", ""]),
            "BIR Form".to_owned(),
            key.clone(),
            "2551Q",
        );
        assert_eq!(recorder.events.borrow().len(), 4);

        forget(&key);
        assert!(!has_live(&key));
        assert!(!folder.path().join(sanitize(&key)).exists());
    }

    #[test]
    fn a_fill_is_not_made_for_a_form_with_no_window() {
        use std::sync::Arc;
        use std::sync::atomic::AtomicBool;
        let folder = tempfile::tempdir().unwrap();
        let recorder = host(folder.path());
        let made = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&made);
        live_update(
            "nobody",
            Box::new(move || {
                flag.store(true, Ordering::Relaxed);
                String::new()
            }),
            Instant::now(),
        );
        assert!(!made.load(Ordering::Relaxed), "the fill is not even made");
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
        request(
            sheet_file(folder.path(), &["a"]),
            "t".to_owned(),
            key.clone(),
            "2551Q",
        );
        assert!(!has_live(&key));
        live_update(&key, Box::new(|| sheet_doc(&["x"])), Instant::now());
        // A host that stops listening (the Stop) takes the preview's liveness with it.
        let recorder = host(folder.path());
        request(
            sheet_file(folder.path(), &["a"]),
            "t".to_owned(),
            key.clone(),
            "2551Q",
        );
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
            sheet_file(folder.path(), &["a"]),
            "t".to_owned(),
            key.clone(),
            "2551Q",
        );
        assert!(hooks.print_preview_has_live(&key));
        let fill = sheet_doc(&["z"]);
        hooks.print_preview_live_update(&key, Box::new(move || fill), Instant::now());
        assert_eq!(
            kinds(&recorder),
            vec![PrintEventKind::Open, PrintEventKind::Update]
        );
        forget(&key);
        assert!(!hooks.print_preview_has_live(&key));
    }

    // Saving ------------------------------------------------------------------------------------------------------

    #[cfg(target_os = "android")]
    #[test]
    fn android_keeps_a_snapshot_until_closed_the_next_request_or_shutdown() {
        let folder = tempfile::tempdir().unwrap();
        let recorder = host(&folder.path().join("previews"));
        let first = key();
        request(
            sheet_file(folder.path(), &["a"]),
            "First".into(),
            first.clone(),
            "2551Q",
        );
        let first_path = STATE.with(|state| state.borrow().sheet_path(&first));
        assert!(first_path.exists());
        assert!(!has_live(&first));
        let generation = crate::print_android::generation();
        let cleanup = crate::print_android::close();
        forget(&first);
        assert_ne!(
            crate::print_android::generation(),
            generation,
            "revoked before Java cleanup runs"
        );
        assert!(!first_path.exists());
        assert!(
            futures::executor::block_on(Print::open_native(
                first,
                "Closed".into(),
                "closed-request".into()
            ))
            .is_err()
        );
        futures::executor::block_on(cleanup);

        let second = key();
        request(
            sheet_file(folder.path(), &["b"]),
            "Second".into(),
            second.clone(),
            "2551Q",
        );
        assert!(!first_path.exists());
        let second_path = STATE.with(|state| state.borrow().sheet_path(&second));
        assert!(second_path.exists());
        assert_eq!(
            kinds(&recorder),
            vec![PrintEventKind::Open, PrintEventKind::Open]
        );

        let empty = folder.path().join("empty.html");
        std::fs::write(&empty, "").unwrap();
        request(empty, "Empty".into(), key(), "2551Q");
        assert_eq!(
            recorder.events.borrow().last().unwrap().kind,
            PrintEventKind::Unavailable
        );
        request(
            folder.path().join("missing.html"),
            "Missing".into(),
            key(),
            "2551Q",
        );
        assert_eq!(
            recorder.events.borrow().last().unwrap().kind,
            PrintEventKind::Unavailable
        );
        assert!(
            futures::executor::block_on(Print::open_native(
                key(),
                "Missing".into(),
                "missing-request".into()
            ))
            .is_err()
        );
        remove_all();
        assert!(!second_path.exists());
    }

    /// Windows pins the preview as its save panel's owner: another app's foreground window and the main window are
    /// rejected, and the one visible unowned preview whose title names the form owns the panel.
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

    // The PDF -----------------------------------------------------------------------------------------------------

    /// What WebKit's createPDF gives for one sheet: a single page of 793 x 1122 CSS pixels.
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
            "MediaBox" => vec![0.into(), 0.into(), 793.into(), 1122.into()],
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
        let html = oracle_sheet("2307-2018", &[]);
        let pdf = assemble_pdf(&pages, &html).expect("assembled");
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("sheet.pdf");
        std::fs::write(&path, &pdf).unwrap();
        let probe = probe_pdf(&path).unwrap();
        assert_eq!(probe.pages, 3, "a page per sheet");
        assert!(
            (probe.width_pt - 594.75).abs() < 0.01 && (probe.height_pt - 841.5).abs() < 0.01,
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

    /// What the system print panel is asked for: PDFKit's operation for the PDF, A4 with no margins, with the panel. The
    /// panel itself is never opened here (a test never shows the real print dialog).
    #[cfg(target_os = "macos")]
    #[test]
    fn the_print_operation_is_a4_with_no_margins_and_the_panel() {
        use objc2::msg_send;
        use objc2::rc::Retained;
        use objc2::runtime::{AnyObject, Bool};
        use objc2_foundation::NSSize;
        let html = oracle_sheet("2307-2018", &[]);
        let pdf = assemble_pdf(
            &[captured_page("BT /F1 18 Tf 72 700 Td (Page) Tj ET")],
            &html,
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
            // A4 to the point: a machine with no printer (a CI runner) reports the sheet in whole points, 595 x 842.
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
        let html = oracle_sheet("2307-2018", &[]);
        assert!(assemble_pdf(&[], &html).is_err());
        assert!(assemble_pdf(&[b"not a pdf".to_vec()], &html).is_err());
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
        #[cfg(all(windows, target_env = "msvc"))]
        let (unremoved_job, held_open, _job_root) = {
            let root = tempfile::tempdir().unwrap();
            let job = root.path().join("job-2551Q-test");
            std::fs::create_dir_all(&job).unwrap();
            std::fs::write(job.join("webview2-profile"), "locked").unwrap();
            let held = windows_print::hold_folder_open_for_test(&job);
            (job, held, root)
        };
        // The app's own default filter (door.rs install_logging): this crate at info.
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
                    #[cfg(all(windows, target_env = "msvc"))]
                    windows_print::remove_job_folder_quick_for_test(&unremoved_job);
                });
            },
        );
        #[cfg(all(windows, target_env = "msvc"))]
        drop(held_open);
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
        #[cfg(all(windows, target_env = "msvc"))]
        {
            let warning = line("print job folder could not be removed; launch sweep will retry it");
            assert!(warning.contains("WARN"), "{warning}");
            assert!(warning.contains("job-2551Q-test"), "{warning}");
            let parent = unremoved_job.parent().unwrap().display().to_string();
            assert!(
                !warning.contains(&parent),
                "the warning carries the folder name, not its home-bearing path: {warning}"
            );
        }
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
        // TODO: in the final clean-up PR that deletes the HTML preview path, flip this subset
        // check to `assert_eq!(CANVAS_FORMS.len(), frozen_forms.len())`.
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
}
