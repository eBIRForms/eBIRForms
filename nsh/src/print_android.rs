//! Android system print preview of a static, private sheet snapshot.
//!
//! The activity comes from NSH's presenting-surface hook, not hidden Android APIs.
//! The Activity, adapter and PrintJob are retained until the preview is closed,
//! because PrintDocumentAdapter owns the PDF bytes while the spooler is up.
//! UI work runs in async native tasks; revocation happens in the synchronous call.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use jni::objects::{GlobalRef, JClass, JObject, JValue};
use jni::{JNIEnv, JavaVM};
use nsh_core::prelude::run_on_main_thread;

type Result<T> = std::result::Result<T, String>;

static VM: OnceLock<Result<JavaVM>> = OnceLock::new();
static GENERATION: AtomicU64 = AtomicU64::new(0);
static PREVIEW: Mutex<Option<Preview>> = Mutex::new(None);

struct Preview {
    activity: GlobalRef,
    job: Option<GlobalRef>,
    // Retained while the job is: the adapter owns the PDF bytes Android's print framework asks for.
    _adapter: Option<GlobalRef>,
}

impl Preview {
    fn dispose(self, env: &mut JNIEnv<'_>, revoked: bool) {
        if let Some(job) = &self.job
            && let Err(error) = self.dismiss_created_job(env, job, revoked)
        {
            let _ = env.exception_clear();
            tracing::warn!(%error, "Android print: could not dismiss preview");
        }
    }

    fn dismiss_created_job(
        &self,
        env: &mut JNIEnv<'_>,
        job: &GlobalRef,
        revoked: bool,
    ) -> Result<()> {
        let state = if revoked {
            let info = java(env.call_method(
                job.as_obj(),
                "getInfo",
                "()Landroid/print/PrintJobInfo;",
                &[],
            ))?
            .l()
            .map_err(|error| error.to_string())?;
            Some(
                java(env.call_method(info, "getState", "()I", &[]))?
                    .i()
                    .map_err(|error| error.to_string())?,
            )
        } else {
            None
        };
        if !crate::print_android_policy::should_dismiss(revoked, state) {
            return Ok(());
        }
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
    let old = {
        let mut kept = PREVIEW
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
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

/// Opens Android's A4 system print preview for a natively rendered PDF. The adapter is a Java
/// `PrintDocumentAdapter` subclass packaged in the app; it writes exactly these bytes to the spooler.
pub(crate) async fn preview(
    pdf: Vec<u8>,
    width_pt: f64,
    height_pt: f64,
    page_count: usize,
    title: String,
    generation: u64,
    request: crate::print::PreviewRequest,
) -> Result<()> {
    ui(move |env| {
        // A job already starting must be retained before close() can take it.
        let mut kept = PREVIEW.lock().map_err(|_| "Android print state is poisoned.")?;
        if GENERATION.load(Ordering::SeqCst) != generation || !request.is_live() {
            return Err("Android print preview was superseded or closed.".into());
        }
        if let Some(old) = kept.take() {
            old.dispose(env, false);
        }
        let activity = nsh::presenting_activity(env)
            .map_err(|error| error.to_string())?
            .ok_or("Android print: the surface presenting this preview is gone.")?;
        let class = adapter_class(env, activity.as_obj())?;
        let bytes = JObject::from(java(env.byte_array_from_slice(&pdf))?);
        let document = JObject::from(java(env.new_string(format!("{title}.pdf")))?);
        let adapter = java(env.new_object(
            class,
            "([BLjava/lang/String;I)V",
            &[
                JValue::Object(&bytes),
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
        let a4 = (width_pt - 595.28).abs() < 0.5 && (height_pt - 841.89).abs() < 0.5;
        let media = if a4 {
            java(env.get_static_field(
                "android/print/PrintAttributes$MediaSize",
                "ISO_A4",
                "Landroid/print/PrintAttributes$MediaSize;",
            ))?
            .l()
            .map_err(|error| error.to_string())?
        } else {
            let media_id = JObject::from(java(env.new_string("ebirforms_sheet"))?);
            let media_label = JObject::from(java(env.new_string("Committed sheet"))?);
            let width_mils = (width_pt * 1000.0 / 72.0).round() as i32;
            let height_mils = (height_pt * 1000.0 / 72.0).round() as i32;
            java(env.new_object(
                "android/print/PrintAttributes$MediaSize",
                "(Ljava/lang/String;Ljava/lang/String;II)V",
                &[
                    JValue::Object(&media_id),
                    JValue::Object(&media_label),
                    JValue::Int(width_mils),
                    JValue::Int(height_mils),
                ],
            ))?
        };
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
            activity,
            job: Some(java(env.new_global_ref(job))?),
            _adapter: Some(adapter_global),
        });
        Ok(())
    })
    .await
}
