//! Android system print preview of a static, private sheet snapshot.
//!
//! The activity comes from NSH's presenting-surface hook, not hidden Android APIs.
//! The PDF is written to a private cache file that the Java adapter streams to the spooler; the adapter deletes it
//! when the print framework finishes with it (printed, cancelled or failed), and so does closing the preview.
//! The Activity, adapter and PrintJob are retained until then. UI work runs in async native tasks; revocation
//! happens in the synchronous call.
//!
//! One exception: a background lock while the app's own preview is up (the system print UI's own next screen covers the
//! app: the file picker of Save as PDF, the printer list, or Home) keeps that preview for the print framework instead of
//! dismissing it (`keep_through_lock`), so Save as PDF and printing still finish. The watcher disposes it once the
//! framework is done with it, or as a close would once it stays unsubmitted for `KEPT_UNSUBMITTED_LIMIT`; any other
//! lock (`release_kept`), a sign-out, a session change and a newer preview dispose it as before.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use jni::objects::{GlobalRef, JClass, JObject, JValue};
use jni::{JNIEnv, JavaVM};
use nsh_core::prelude::{blocking, run_on_main_thread};

use crate::print_android_policy::{
    KEPT_UNSUBMITTED_LIMIT, Media, clear_print_cache, job_ended, kept_preview_stays, lock_keeps_preview, media_for,
    should_dismiss,
};

type Result<T> = std::result::Result<T, String>;

static VM: OnceLock<Result<JavaVM>> = OnceLock::new();
static GENERATION: AtomicU64 = AtomicU64::new(0);
static PREVIEW: Mutex<Option<Preview>> = Mutex::new(None);
/// The request whose system print preview is up, for the host's `Print.nativeShown`.
static SHOWN: Mutex<Option<String>> = Mutex::new(None);
/// The request whose preview a background lock kept for the print framework, and when that lock came. Locked after
/// `PREVIEW` wherever both are held.
static KEPT: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// How often a shown preview asks its adapter whether the print framework has finished with it.
const FINISH_POLL: Duration = Duration::from_millis(250);
/// The folder under the app's cache directory that holds the PDF of the preview that is up.
const CACHE_FOLDER: &str = "ebirforms-print";

struct Preview {
    request_id: String,
    activity: GlobalRef,
    job: GlobalRef,
    adapter: GlobalRef,
    file: PathBuf,
}

impl Preview {
    /// Ends this preview: an unsubmitted job is cancelled and, with `bring_forward`, the app's Activity is brought back
    /// over the spooler. The PDF file is deleted once nothing can read it any more (the job was cancelled or is over, or
    /// the framework finished).
    fn dispose(self, env: &mut JNIEnv<'_>, bring_forward: bool) {
        let finished = self.finished(env).unwrap_or(false);
        let ended = job_ended(self.job_state(env).unwrap_or(None));
        let dismissed = match self.dismiss_created_job(env, bring_forward) {
            Ok(dismissed) => dismissed,
            Err(error) => {
                let _ = env.exception_clear();
                tracing::warn!(%error, "Android print: could not dismiss preview");
                false
            }
        };
        if finished || ended || dismissed {
            remove_file(&self.file);
        }
    }

    fn finished(&self, env: &mut JNIEnv<'_>) -> Result<bool> {
        java(env.call_method(self.adapter.as_obj(), "isFinished", "()Z", &[]))?
            .z()
            .map_err(|error| error.to_string())
    }

    /// The job's `PrintJobInfo` state, or `None` once the spooler no longer knows the job.
    fn job_state(&self, env: &mut JNIEnv<'_>) -> Result<Option<i32>> {
        let info = java(env.call_method(
            self.job.as_obj(),
            "getInfo",
            "()Landroid/print/PrintJobInfo;",
            &[],
        ))?
        .l()
        .map_err(|error| error.to_string())?;
        if info.is_null() {
            return Ok(None);
        }
        Ok(Some(
            java(env.call_method(info, "getState", "()I", &[]))?
                .i()
                .map_err(|error| error.to_string())?,
        ))
    }

    fn dismiss_created_job(&self, env: &mut JNIEnv<'_>, bring_forward: bool) -> Result<bool> {
        if !should_dismiss(self.job_state(env)?) {
            return Ok(false);
        }
        // Cancelling ends the job even when Android refuses the Activity launch below (the app is in the background,
        // for example behind a screen lock).
        java(env.call_method(self.job.as_obj(), "cancel", "()V", &[]))?;
        if !bring_forward {
            return Ok(true);
        }
        if let Err(error) = self.bring_activity_forward(env) {
            let _ = env.exception_clear();
            tracing::warn!(%error, "Android print: the app could not come back over the cancelled preview");
        }
        Ok(true)
    }

    fn bring_activity_forward(&self, env: &mut JNIEnv<'_>) -> Result<()> {
        let class = java(env.call_method(
            self.activity.as_obj(),
            "getClass",
            "()Ljava/lang/Class;",
            &[],
        ))?
        .l()
        .map_err(|error| error.to_string())?;
        let intent = java(env.new_object(
            "android/content/Intent",
            "(Landroid/content/Context;Ljava/lang/Class;)V",
            &[
                JValue::Object(self.activity.as_obj()),
                JValue::Object(&class),
            ],
        ))?;
        const CLEAR_TOP_SINGLE_TOP: i32 = 0x04000000 | 0x20000000;
        java(env.call_method(
            &intent,
            "addFlags",
            "(I)Landroid/content/Intent;",
            &[JValue::Int(CLEAR_TOP_SINGLE_TOP)],
        ))?;
        java(env.call_method(
            self.activity.as_obj(),
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[JValue::Object(&intent)],
        ))?;
        Ok(())
    }
}

fn remove_file(path: &Path) {
    if let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(%error, "Android print: could not delete the preview's PDF");
    }
}

fn set_shown(request_id: Option<&str>) {
    *SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = request_id.map(str::to_owned);
}

fn clear_shown(request_id: &str) {
    let mut shown = SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if shown.as_deref() == Some(request_id) {
        *shown = None;
    }
}

/// Whether any system print preview is up.
pub(crate) fn any_shown() -> bool {
    SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .is_some()
}

/// Cancels the system print preview that is up, as the person cancelling it would (the test environment's
/// `test.cancel_print_panel`): the job is cancelled and the app comes back. The preview is released once the print
/// framework finishes with the adapter. Answers whether a preview was cancelled.
pub(crate) fn cancel_shown() -> bool {
    let kept = PREVIEW
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(preview) = kept.as_ref() else {
        return false;
    };
    // The agent's thread, attached for this call; the local frame frees every reference the calls make.
    let cancelled = vm()
        .and_then(|vm| java(vm.attach_current_thread()))
        .and_then(|mut env| {
            let result = java(env.with_local_frame(32, |env| {
                Ok::<_, jni::errors::Error>(preview.dismiss_created_job(env, true))
            }))
            .and_then(|result| result);
            if result.is_err() {
                let _ = env.exception_clear();
            }
            result
        });
    match cancelled {
        Ok(cancelled) => cancelled,
        Err(error) => {
            tracing::warn!(%error, "Android print: could not cancel the preview");
            false
        }
    }
}

/// Whether this request's system print preview is up: shown, and the print framework has not finished with it.
pub(crate) fn shown(request_id: &str) -> bool {
    SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_deref()
        == Some(request_id)
}

pub(crate) fn java<T>(value: jni::errors::Result<T>) -> Result<T> {
    value.map_err(|error| error.to_string())
}

pub(crate) fn vm() -> Result<&'static JavaVM> {
    VM.get_or_init(|| {
        // SAFETY: NSH initializes ndk-context with the process's live JavaVM before app code runs.
        unsafe { JavaVM::from_raw(ndk_context::android_context().vm().cast()) }
            .map_err(|error| error.to_string())
    })
    .as_ref()
    .map_err(Clone::clone)
}

pub(crate) async fn ui<R: Send + 'static>(
    work: impl FnOnce(&mut JNIEnv<'_>) -> Result<R> + Send + 'static,
) -> Result<R> {
    run_on_main_thread(move || {
        let mut env = java(vm()?.attach_current_thread())?;
        let result = java(env.with_local_frame(64, |env| Ok::<_, jni::errors::Error>(work(env))))?;
        if java(env.exception_check())? {
            let exception = java(env.exception_occurred())?;
            java(env.exception_clear())?;
            let detail = env
                .call_method(exception, "toString", "()Ljava/lang/String;", &[])
                .and_then(|value| value.l())
                .and_then(|value| {
                    env.get_string(&value.into())
                        .map(|s| s.to_string_lossy().into_owned())
                });
            let _ = env.exception_clear();
            return Err(format!(
                "Android print: {}",
                detail.unwrap_or_else(|_| { "Java API failed.".into() })
            ));
        }
        result
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The foreground Activity for Android features that predate the print preview's presenting-surface
/// hook (export and phone hooks). ActivityThread/mActivities/ActivityClientRecord are hidden Android
/// APIs: OEM or Android changes may deny this lookup, so callers fail rather than guess an Activity.
pub(crate) fn foreground_activity<'a>(env: &mut JNIEnv<'a>) -> Result<JObject<'a>> {
    let thread = java(env.call_static_method(
        "android/app/ActivityThread",
        "currentActivityThread",
        "()Landroid/app/ActivityThread;",
        &[],
    ))?
    .l()
    .map_err(|e| e.to_string())?;
    let activities = java(env.get_field(thread, "mActivities", "Landroid/util/ArrayMap;"))?
        .l()
        .map_err(|e| e.to_string())?;
    let values = java(env.call_method(activities, "values", "()Ljava/util/Collection;", &[]))?
        .l()
        .map_err(|e| e.to_string())?;
    let iterator = java(env.call_method(values, "iterator", "()Ljava/util/Iterator;", &[]))?
        .l()
        .map_err(|e| e.to_string())?;
    while java(env.call_method(&iterator, "hasNext", "()Z", &[]))?
        .z()
        .map_err(|e| e.to_string())?
    {
        let record = java(env.call_method(&iterator, "next", "()Ljava/lang/Object;", &[]))?
            .l()
            .map_err(|e| e.to_string())?;
        let paused = java(env.get_field(&record, "paused", "Z"))?
            .z()
            .map_err(|e| e.to_string())?;
        if !paused {
            let activity = java(env.get_field(&record, "activity", "Landroid/app/Activity;"))?
                .l()
                .map_err(|e| e.to_string())?;
            if !activity.is_null() {
                return Ok(activity);
            }
        }
        java(env.delete_local_ref(record))?;
    }
    Err("Android print: no foreground Activity was found via ActivityThread.mActivities.".into())
}

/// Cancels loading of a superseded sheet without accessing JNI from the sync hook.
pub(crate) fn invalidate() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
}

pub(crate) fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

/// Revokes synchronously, before the returned Java cleanup task is started.
pub(crate) fn close() -> impl Future<Output = ()> {
    invalidate();
    set_shown(None);
    let old = {
        let mut kept = PREVIEW
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        set_kept(None);
        kept.take()
    };
    async move {
        let Some(old) = old else {
            return;
        };
        if let Err(error) = ui(move |env| {
            old.dispose(env, true);
            Ok(())
        })
        .await
        {
            tracing::warn!(%error, "Android print: could not close preview");
        }
    }
}

fn set_kept(kept: Option<(String, Instant)>) {
    *KEPT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = kept;
}

/// How long ago the lock that kept `request_id`'s preview came, if that preview is the kept one.
fn kept_since(request_id: &str) -> Option<Duration> {
    KEPT.lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .filter(|(kept, _)| kept == request_id)
        .map(|(_, since)| since.elapsed())
}

/// A background lock keeps the system print UI over the app: this request's preview, if it is the one shown, stays with
/// its job, adapter and PDF for the print framework (no cancel, the app is not brought forward), and is no longer the
/// shown preview. Asked again for the preview already kept, it stays with its first lock's time (the limit counts from
/// there). Answers false when it is neither; the caller then closes it as before.
pub(crate) fn keep_through_lock(request_id: &str) -> bool {
    let shown = SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let kept = PREVIEW
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(preview) = kept.as_ref() else {
        return false;
    };
    let already_kept = kept_since(request_id).is_some();
    if !lock_keeps_preview(request_id, &preview.request_id, shown.as_deref(), already_kept) {
        return false;
    }
    if !already_kept {
        set_kept(Some((request_id.to_owned(), Instant::now())));
    }
    drop(kept);
    invalidate();
    set_shown(None);
    true
}

/// The session's reset during a lock that kept a preview: revokes as `close` does but leaves the kept preview to the
/// print framework. With nothing kept it is `close`.
pub(crate) fn close_unkept() -> impl Future<Output = ()> {
    let kept_is_up = {
        let kept = PREVIEW
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        kept.as_ref()
            .is_some_and(|preview| kept_since(&preview.request_id).is_some())
    };
    let closing = if kept_is_up {
        invalidate();
        set_shown(None);
        None
    } else {
        Some(close())
    };
    async move {
        if let Some(closing) = closing {
            closing.await;
        }
    }
}

/// Any other lock while a preview is kept: an unsubmitted one is disposed as a close disposes it, a submitted one is left
/// to finish as any preview is (the keep ends either way).
pub(crate) fn release_kept() -> impl Future<Output = ()> {
    settle_kept(Duration::ZERO, true, true)
}

/// The way back in (the app unlocked again): a kept preview the print framework is done with, or that stayed
/// unsubmitted past the limit, is disposed now if the watcher has not done it yet.
pub(crate) fn sweep_kept() -> impl Future<Output = ()> {
    settle_kept(KEPT_UNSUBMITTED_LIMIT, false, false)
}

fn settle_kept(limit: Duration, bring_forward: bool, end_keep: bool) -> impl Future<Output = ()> {
    async move {
        if let Err(error) = ui(move |env| {
            let mut kept = PREVIEW.lock().map_err(|_| "Android print state is poisoned.")?;
            let Some(preview) = kept.as_ref() else {
                return Ok(());
            };
            let Some(since) = kept_since(&preview.request_id) else {
                return Ok(());
            };
            if kept_preview_stays(preview.finished(env)?, preview.job_state(env)?, since, limit) {
                if end_keep {
                    set_kept(None);
                }
                return Ok(());
            }
            set_kept(None);
            if let Some(preview) = kept.take() {
                preview.dispose(env, bring_forward);
            }
            Ok(())
        })
        .await
        {
            tracing::warn!(%error, "Android print: could not settle the kept preview");
        }
    }
}

/// Loads the app's own adapter class through the presenting activity's class loader. JNI's
/// `FindClass` is loader-dependent on Android; the activity loader is the one that always sees app classes.
fn adapter_class<'a>(env: &mut JNIEnv<'a>, activity: &JObject<'a>) -> Result<JClass<'a>> {
    let loader =
        java(env.call_method(activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[]))?
            .l()
            .map_err(|error| error.to_string())?;
    let name = JObject::from(java(
        env.new_string("com.buwiz.ebirforms.print.NativePdfPrintDocumentAdapter"),
    )?);
    let class = java(env.call_method(
        loader,
        "loadClass",
        "(Ljava/lang/String;)Ljava/lang/Class;",
        &[JValue::Object(&name)],
    ))?
    .l()
    .map_err(|error| error.to_string())?;
    Ok(JClass::from(class))
}

/// The app's private cache folder for print PDFs (`Context.getCacheDir()/ebirforms-print`).
/// App start: deletes what an earlier process left in the print cache folder (the PDF of a preview it never closed, when
/// it died), as `write_pdf` does before the next print, so none of it waits in the private cache until then. Once per
/// process; a preview already up keeps its PDF.
pub(crate) fn clear_cache_at_start() {
    static CLEARED: std::sync::Once = std::sync::Once::new();
    CLEARED.call_once(|| {
        if let Err(error) = clear_cache_now() {
            tracing::warn!(%error, "Android print: could not clear the print cache at start");
        }
    });
}

fn clear_cache_now() -> Result<()> {
    let mut env = java(vm()?.attach_current_thread())?;
    let folder = java(env.with_local_frame(16, |env| {
        // SAFETY: NSH initializes ndk-context with a global reference to the app's live Context before app code runs. This
        // borrows it: a JObject deletes no reference when dropped.
        let context = unsafe { JObject::from_raw(ndk_context::android_context().context().cast()) };
        Ok::<_, jni::errors::Error>(cache_folder(env, &context))
    }))?;
    if java(env.exception_check())? {
        java(env.exception_clear())?;
        return Err("Android print: the app's cache folder is unknown.".into());
    }
    let folder = folder?;
    let keep = PREVIEW
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .map(|preview| preview.file.clone());
    clear_print_cache(&folder, keep.as_deref());
    Ok(())
}

fn cache_folder(env: &mut JNIEnv<'_>, activity: &JObject<'_>) -> Result<PathBuf> {
    let dir = java(env.call_method(activity, "getCacheDir", "()Ljava/io/File;", &[]))?
        .l()
        .map_err(|error| error.to_string())?;
    let path = java(env.call_method(dir, "getAbsolutePath", "()Ljava/lang/String;", &[]))?
        .l()
        .map_err(|error| error.to_string())?;
    let path: String = java(env.get_string(&path.into()))?.into();
    Ok(PathBuf::from(path).join(CACHE_FOLDER))
}

/// Writes the PDF for `generation` and deletes every other file in the folder except `keep` (the PDF of a preview that
/// is still up): earlier runs' leftovers never outlive the next print.
fn write_pdf(
    folder: &Path,
    generation: u64,
    pdf: &[u8],
    keep: Option<&Path>,
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(folder)?;
    clear_print_cache(folder, keep);
    let file = folder.join(format!("print-{}-{generation}.pdf", std::process::id()));
    std::fs::write(&file, pdf)?;
    Ok(file)
}

fn media_size<'a>(env: &mut JNIEnv<'a>, width_pt: f64, height_pt: f64) -> Result<JObject<'a>> {
    let a4 = |env: &mut JNIEnv<'a>| -> Result<JObject<'a>> {
        java(env.get_static_field(
            "android/print/PrintAttributes$MediaSize",
            "ISO_A4",
            "Landroid/print/PrintAttributes$MediaSize;",
        ))?
        .l()
        .map_err(|error| error.to_string())
    };
    match media_for(width_pt, height_pt) {
        Media::A4Portrait => a4(env),
        Media::A4Landscape => {
            let portrait = a4(env)?;
            java(env.call_method(
                portrait,
                "asLandscape",
                "()Landroid/print/PrintAttributes$MediaSize;",
                &[],
            ))?
            .l()
            .map_err(|error| error.to_string())
        }
        Media::Custom {
            width_mils,
            height_mils,
        } => {
            let media_id = JObject::from(java(env.new_string("ebirforms_sheet"))?);
            let media_label = JObject::from(java(env.new_string("Committed sheet"))?);
            java(env.new_object(
                "android/print/PrintAttributes$MediaSize",
                "(Ljava/lang/String;Ljava/lang/String;II)V",
                &[
                    JValue::Object(&media_id),
                    JValue::Object(&media_label),
                    JValue::Int(width_mils),
                    JValue::Int(height_mils),
                ],
            ))
        }
    }
}

/// Opens Android's system print preview for a natively rendered PDF and resolves once the print framework has finished
/// with it (the person printed or cancelled, or the job failed), or once the preview was closed or replaced. The adapter
/// is a Java `PrintDocumentAdapter` subclass packaged in the app; it streams exactly these bytes to the spooler.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn preview(
    pdf: Vec<u8>,
    width_pt: f64,
    height_pt: f64,
    page_count: usize,
    title: String,
    generation: u64,
    request: crate::print::PreviewRequest,
    request_id: String,
) -> Result<()> {
    let folder = ui(|env| {
        let activity = nsh::presenting_activity(env)
            .map_err(|error| error.to_string())?
            .ok_or("Android print: the surface presenting this preview is gone.")?;
        cache_folder(env, activity.as_obj())
    })
    .await?;
    let keep = PREVIEW
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .as_ref()
        .map(|kept| kept.file.clone());
    let file = blocking(move || write_pdf(&folder, generation, &pdf, keep.as_deref()))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("Android print: could not write the PDF: {error}"))?;
    let path = file.clone();
    let shown_request = request_id.clone();
    let presented = ui(move |env| {
        // A job already starting must be retained before close() can take it.
        let mut kept = PREVIEW.lock().map_err(|_| "Android print state is poisoned.")?;
        if GENERATION.load(Ordering::SeqCst) != generation || !request.is_live() {
            return Err("Android print preview was superseded or closed.".into());
        }
        if let Some(old) = kept.take() {
            set_kept(None);
            old.dispose(env, true);
        }
        let activity = nsh::presenting_activity(env)
            .map_err(|error| error.to_string())?
            .ok_or("Android print: the surface presenting this preview is gone.")?;
        let class = adapter_class(env, activity.as_obj())?;
        let pdf_path = JObject::from(java(env.new_string(path.to_string_lossy()))?);
        let document = JObject::from(java(env.new_string(format!("{title}.pdf")))?);
        let adapter = java(env.new_object(
            class,
            "(Ljava/lang/String;Ljava/lang/String;I)V",
            &[
                JValue::Object(&pdf_path),
                JValue::Object(&document),
                JValue::Int(page_count as i32),
            ],
        ))?;
        let title = JObject::from(java(env.new_string(title))?);
        let service = JObject::from(java(env.new_string("print"))?);
        let manager = java(env.call_method(
            &activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&service)],
        ))?
        .l()
        .map_err(|error| error.to_string())?;
        let builder = java(env.new_object("android/print/PrintAttributes$Builder", "()V", &[]))?;
        let media = media_size(env, width_pt, height_pt)?;
        java(env.call_method(
            &builder,
            "setMediaSize",
            "(Landroid/print/PrintAttributes$MediaSize;)Landroid/print/PrintAttributes$Builder;",
            &[JValue::Object(&media)],
        ))?;
        // Android's public PrintAttributes API has no scale factor. Asking for the sheet's exact
        // media size with no minimum printable margins is what keeps the print service from
        // shrinking the already composed PDF into a smaller printable area.
        let no_margins = java(env.get_static_field(
            "android/print/PrintAttributes$Margins",
            "NO_MARGINS",
            "Landroid/print/PrintAttributes$Margins;",
        ))?
        .l()
        .map_err(|error| error.to_string())?;
        java(env.call_method(
            &builder,
            "setMinMargins",
            "(Landroid/print/PrintAttributes$Margins;)Landroid/print/PrintAttributes$Builder;",
            &[JValue::Object(&no_margins)],
        ))?;
        let attributes = java(env.call_method(builder, "build", "()Landroid/print/PrintAttributes;", &[]))?
            .l()
            .map_err(|error| error.to_string())?;
        if GENERATION.load(Ordering::SeqCst) != generation || !request.is_live() {
            return Err("Android print preview was superseded or closed.".into());
        }
        let adapter_global = java(env.new_global_ref(&adapter))?;
        let job = java(env.call_method(
            manager,
            "print",
            "(Ljava/lang/String;Landroid/print/PrintDocumentAdapter;Landroid/print/PrintAttributes;)Landroid/print/PrintJob;",
            &[JValue::Object(&title), JValue::Object(&adapter), JValue::Object(&attributes)],
        ))?
        .l()
        .map_err(|error| error.to_string())?;
        if job.is_null() {
            return Err("Android print manager returned no print job.".into());
        }
        *kept = Some(Preview {
            request_id: shown_request.clone(),
            activity,
            job: java(env.new_global_ref(job))?,
            adapter: adapter_global,
            file: path,
        });
        set_shown(Some(&shown_request));
        Ok(())
    })
    .await;
    if let Err(error) = presented {
        remove_file(&file);
        return Err(error);
    }
    watch_until_finished(&request_id).await;
    clear_shown(&request_id);
    Ok(())
}

/// Waits until the print framework has finished with this request's adapter, then releases the preview (its adapter,
/// job and PDF). Returns at once when the preview was closed or replaced: whoever did that released it.
async fn watch_until_finished(request_id: &str) {
    loop {
        if blocking(|| std::thread::sleep(FINISH_POLL)).await.is_err() {
            return;
        }
        let ours = request_id.to_owned();
        let done = ui(move |env| {
            let mut kept = PREVIEW
                .lock()
                .map_err(|_| "Android print state is poisoned.")?;
            let Some(preview) = kept.as_ref().filter(|preview| preview.request_id == ours) else {
                return Ok(true);
            };
            let stays = match kept_since(&ours) {
                // Kept through a lock: until the framework is done, or as a close once it stays unsubmitted too long.
                Some(since) => kept_preview_stays(
                    preview.finished(env)?,
                    preview.job_state(env)?,
                    since,
                    KEPT_UNSUBMITTED_LIMIT,
                ),
                None => !preview.finished(env)?,
            };
            if stays {
                return Ok(false);
            }
            set_kept(None);
            if let Some(preview) = kept.take() {
                preview.dispose(env, false);
            }
            Ok(true)
        })
        .await;
        match done {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(%error, "Android print: could not tell whether the preview finished");
                return;
            }
        }
    }
}
