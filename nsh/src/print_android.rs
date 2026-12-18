//! Android system print preview of a static, private sheet snapshot.
//!
//! The activity comes from NSH's presenting-surface hook, not hidden Android APIs.
//! The PDF is written to a private cache file that the Java adapter streams to the spooler; the adapter deletes it
//! when the print framework finishes with it (printed, cancelled or failed), and so does closing the preview.
//! The Activity, adapter and PrintJob are retained until then. UI work runs in async native tasks; revocation
//! happens in the synchronous call.
//!
//! Shell tells this module every lifecycle change (`lifecycle`). At the edge to the background a preview that is up is
//! kept for the print framework when the system print UI's own next screen covers the app (Save as PDF's file picker,
//! the printer list) or its job was submitted, so Save as PDF and printing still finish; when the person left the
//! preview itself (Home, Recents, screen off) it ends there and the app's task is removed. The watcher disposes a kept
//! preview once the framework is done with it, or as a close the first time the app is started again more than
//! `KEPT_UNSUBMITTED_LIMIT` after the first keep (Android freezes an app soon after it goes to the background; meanwhile
//! nothing of the form is on screen or in Recents, whose card shows the picker or the printer list, and the PDF stays in
//! the app-private cache until that return or the next cold start's clear); any other lock
//! (`release_kept`), a sign-out, a session change and a newer preview dispose it as before.
//!
//! How an unsubmitted preview ends depends on where the app is (`dispose_route`): `PrintJob.cancel()` does not end an
//! unsubmitted job, so while the app is started its Activity comes forward with CLEAR_TOP (the spooler then cancels its
//! own job); from the background, where Android refuses that launch, the PDF is deleted and the app's task is removed, so
//! Recents keeps no picture of the form. If no task can be removed, the next start edge brings the app forward instead.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use jni::objects::{GlobalRef, JClass, JObject, JValue};
use jni::{JNIEnv, JavaVM};
use nsh_core::prelude::{blocking, run_on_main_thread};

use crate::print_android_policy::{
    AppTaskSeen, AtBackground, AtStartEdge, DisposeRoute, KEPT_UNSUBMITTED_LIMIT, Media, at_background, at_start_edge,
    clear_print_cache, dispose_route, job_ended, kept_preview_stays, late_close_waits, lock_keeps_preview, media_for,
    left_preview_still_up, preview_screen_to_remember, should_dismiss, task_to_remove,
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
/// Whether the app is started (active, or inactive under the translucent print preview) as Shell last told; false in the
/// background. Decides how an unsubmitted preview ends (`dispose_route`).
static APP_STARTED: AtomicBool = AtomicBool::new(true);
/// A preview whose task could not be removed from the background: its PDF is gone, its job may still be unsubmitted, and
/// the next start edge ends it (`at_start_edge`).
static RETURN_PENDING: Mutex<Option<Preview>> = Mutex::new(None);
/// Whether Shell last reported the app active: the first edge from active to inactive under a newly shown preview
/// remembers the preview's own Activity (`remember_preview_screen`).
static APP_ACTIVE: AtomicBool = AtomicBool::new(true);
/// The preview's own Activity as (request id, package, class), remembered at that edge (`preview_screen_to_remember`)
/// and forgotten with the preview.
static PREVIEW_SCREEN: Mutex<Option<(String, String, String)>> = Mutex::new(None);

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
    /// Ends this preview as `dispose_route` says for its job and where the app is: a submitted job is left to finish (its
    /// PDF deleted once nothing reads it); an unsubmitted one ends by bringing the app forward while it is started, or by
    /// deleting the PDF and removing the app's task from the background.
    fn dispose(self, env: &mut JNIEnv<'_>) {
        let started = APP_STARTED.load(Ordering::SeqCst) || app_visible(env).unwrap_or(false);
        self.end(env, started);
    }

    /// `dispose` with where the app is already known: `started` false for the preview the person left at the edge to
    /// the background.
    fn end(self, env: &mut JNIEnv<'_>, started: bool) {
        let finished = self.finished(env).unwrap_or(false);
        let state = self.job_state(env).unwrap_or(None);
        match dispose_route(state, started) {
            DisposeRoute::LeaveToFinish => {
                if finished || state.is_none() || job_ended(state) {
                    remove_file(&self.file);
                }
            }
            DisposeRoute::BringForward => {
                if let Err(error) = self.dismiss_created_job(env) {
                    let _ = env.exception_clear();
                    tracing::warn!(%error, "Android print: could not dismiss preview");
                }
                remove_file(&self.file);
            }
            DisposeRoute::RemoveTask => {
                remove_file(&self.file);
                if let Err(error) = self.remove_task(env) {
                    let _ = env.exception_clear();
                    tracing::warn!(%error, "Android print: could not remove the app's task; the next start edge ends the preview");
                    *RETURN_PENDING
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(self);
                }
            }
        }
    }

    /// Removes the app's task that holds this preview (`task_to_remove`): its Activities finish and Recents drops it.
    fn remove_task(&self, env: &mut JNIEnv<'_>) -> Result<()> {
        let activity = self.activity.as_obj();
        let activity_task = java(java(env.call_method(activity, "getTaskId", "()I", &[]))?.i())?;
        let class = java(java(env.call_method(activity, "getClass", "()Ljava/lang/Class;", &[]))?.l())?;
        let class = java(java(env.call_method(&class, "getName", "()Ljava/lang/String;", &[]))?.l())?;
        let class: String = java(env.get_string(&class.into()))?.into();
        let tasks = app_tasks(env, activity)?;
        let seen: Vec<AppTaskSeen<'_>> = tasks
            .iter()
            .map(|task| AppTaskSeen {
                id: task.id,
                base: task.base.as_deref(),
                top: task.top.as_ref().map(|(_, class)| class.as_str()),
            })
            .collect();
        let Some(index) = task_to_remove(&seen, activity_task, &class) else {
            return Err(format!("Android print: no task of the app holds the preview (task {activity_task})."));
        };
        java(env.call_method(&tasks[index].task, "finishAndRemoveTask", "()V", &[]))?;
        Ok(())
    }

    /// The next start edge for a preview whose task could not be removed: still unsubmitted, the app comes forward now.
    fn end_at_start(self, env: &mut JNIEnv<'_>) {
        let state = self.job_state(env).unwrap_or(None);
        if at_start_edge(state) == AtStartEdge::BringForward
            && let Err(error) = self.dismiss_created_job(env)
        {
            let _ = env.exception_clear();
            tracing::warn!(%error, "Android print: could not end the preview at the start edge");
        }
        remove_file(&self.file);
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

    /// An unsubmitted job: cancelled, and the app's Activity brought forward over the spooler (which ends it). Answers
    /// whether the job was unsubmitted.
    fn dismiss_created_job(&self, env: &mut JNIEnv<'_>) -> Result<bool> {
        if !should_dismiss(self.job_state(env)?) {
            return Ok(false);
        }
        // On Android 15 `cancel` does not end an unsubmitted job: the system only asks the job's print service, which an
        // unsubmitted job does not have yet. Bringing the app forward below is what ends it: CLEAR_TOP finishes the
        // spooler's PrintActivity, and the spooler cancels its own job. Android refuses that launch from the background,
        // where `dispose` removes the app's task instead.
        java(env.call_method(self.job.as_obj(), "cancel", "()V", &[]))?;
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
                Ok::<_, jni::errors::Error>(preview.dismiss_created_job(env))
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
    forget_preview_screen();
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
            old.dispose(env);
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

/// Shell's report of a lifecycle change (`active`, `inactive`, `background`), made before the lock it may cause. At the
/// edge to the background it answers what happened to the app's preview (`at_background`): `kept` for the print framework
/// (the lock then keeps it), `left` (ended: its PDF deleted now, the app's task removed by the returned work), or `none`.
/// At the next start edge the returned work ends a preview whose task could not be removed. Any other change: `none`.
pub(crate) fn lifecycle(now: &str) -> (&'static str, impl Future<Output = ()> + use<>) {
    let started = now != "background";
    let was_started = APP_STARTED.swap(started, Ordering::SeqCst);
    if APP_ACTIVE.swap(now == "active", Ordering::SeqCst) && now == "inactive" {
        remember_preview_screen();
    }
    let mut answer = "none";
    let mut leaving = None;
    if was_started && !started {
        match background_edge() {
            (AtBackground::Keep, _) => answer = "kept",
            (AtBackground::Leave, preview) => {
                answer = "left";
                leaving = preview;
            }
            (AtBackground::Nothing, _) => {}
        }
    }
    let returning = if !was_started && started {
        RETURN_PENDING
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
    } else {
        None
    };
    let work = async move {
        if let Some((preview, screen)) = leaving {
            end_left(preview, screen).await;
        }
        if let Some(preview) = returning
            && let Err(error) = ui(move |env| {
                preview.end_at_start(env);
                Ok(())
            })
            .await
        {
            tracing::warn!(%error, "Android print: could not end the preview at the start edge");
        }
    };
    (answer, work)
}

/// How many times, `FINISH_POLL` apart, the task's top is checked after a preview the person left was ended by bringing
/// the app forward.
const LEFT_CHECKS: usize = 2;

/// Ends the preview the person left (its PDF already deleted at the edge). Read as `dispose` reads it: a return already
/// under way brings the app forward, otherwise the app's task is removed. Privacy wins on doubt: after a bring-forward
/// (which Android refuses from the background) the task's top is checked again, and while the preview may still be up
/// (`left_preview_still_up`) and Shell has reported no start since the edge, the task is removed after all.
async fn end_left(preview: Preview, screen: Option<(String, String)>) {
    let forward = ui(move |env| {
        let started = APP_STARTED.load(Ordering::SeqCst) || app_visible(env).unwrap_or(false);
        if !started {
            preview.end(env, false);
            return Ok(None);
        }
        if let Err(error) = preview.dismiss_created_job(env) {
            let _ = env.exception_clear();
            tracing::warn!(%error, "Android print: could not bring the app forward over the preview the person left");
        }
        Ok(Some(preview))
    })
    .await;
    let mut preview = match forward {
        Ok(Some(preview)) => preview,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(%error, "Android print: could not end the preview the person left");
            return;
        }
    };
    let mut still_up = true;
    for _ in 0..LEFT_CHECKS {
        if blocking(|| std::thread::sleep(FINISH_POLL)).await.is_err() {
            break;
        }
        let screen = screen.clone();
        let checked = ui(move |env| {
            if APP_STARTED.load(Ordering::SeqCst) {
                return Ok((preview, false));
            }
            let top = app_task_top(env, preview.activity.as_obj()).unwrap_or(None);
            let top = top.as_ref().map(|(package, class)| (package.as_str(), class.as_str()));
            let screen = screen.as_ref().map(|(package, class)| (package.as_str(), class.as_str()));
            Ok((preview, left_preview_still_up(top, screen)))
        })
        .await;
        match checked {
            Ok((back, up)) => {
                preview = back;
                still_up = up;
                if !still_up {
                    return;
                }
            }
            Err(error) => {
                tracing::warn!(%error, "Android print: could not check the task after bringing the app forward");
                return;
            }
        }
    }
    if still_up
        && let Err(error) = ui(move |env| {
            if APP_STARTED.load(Ordering::SeqCst) {
                return Ok(());
            }
            if let Err(error) = preview.remove_task(env) {
                let _ = env.exception_clear();
                tracing::warn!(%error, "Android print: could not remove the app's task; the next start edge ends the preview");
                *RETURN_PENDING
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(preview);
            }
            Ok(())
        })
        .await
    {
        tracing::warn!(%error, "Android print: could not remove the task of the preview the person left");
    }
}

/// The app's first edge from active to inactive under a newly shown preview, on the caller's thread: remembers the top of
/// the app's task as the preview's own Activity when it is another app's (`preview_screen_to_remember`), once per preview.
fn remember_preview_screen() {
    let shown = SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let guard = PREVIEW
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(preview) = guard.as_ref().filter(|preview| shown.as_deref() == Some(preview.request_id.as_str())) else {
        return;
    };
    let mut screen = PREVIEW_SCREEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if screen.as_ref().is_some_and(|(request_id, _, _)| *request_id == preview.request_id) {
        return;
    }
    let seen = (|| -> Result<(String, Option<(String, String)>)> {
        let mut env = java(vm()?.attach_current_thread())?;
        let seen = java(env.with_local_frame(64, |env| {
            Ok::<_, jni::errors::Error>((|| {
                let package = java(java(env.call_method(
                    preview.activity.as_obj(),
                    "getPackageName",
                    "()Ljava/lang/String;",
                    &[],
                ))?
                .l())?;
                let package: String = java(env.get_string(&package.into()))?.into();
                Ok((package, app_task_top(env, preview.activity.as_obj())?))
            })())
        }))?;
        if java(env.exception_check())? {
            java(env.exception_clear())?;
        }
        seen
    })();
    match seen {
        Ok((package, top)) => {
            let top = top.as_ref().map(|(package, class)| (package.as_str(), class.as_str()));
            if let Some((top_package, class)) = preview_screen_to_remember(top, &package) {
                *screen = Some((preview.request_id.clone(), top_package.to_owned(), class.to_owned()));
            }
        }
        Err(error) => tracing::warn!(%error, "Android print: could not read the preview's own screen"),
    }
}

fn forget_preview_screen() {
    *PREVIEW_SCREEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

/// The edge to the background, on the caller's thread: decides from the preview's job and the top of the app's task.
/// Keep: the preview stays (kept from now, or still kept from the first keep: the limit counts from there). Leave: the
/// preview is taken, its markers cleared and its PDF deleted at once; the caller removes the app's task.
fn background_edge() -> (AtBackground, Option<(Preview, Option<(String, String)>)>) {
    let shown = SHOWN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let mut guard = PREVIEW
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let Some(preview) = guard.as_ref() else {
        forget_preview_screen();
        return (AtBackground::Nothing, None);
    };
    let kept = kept_since(&preview.request_id).is_some();
    if !kept && shown.as_deref() != Some(preview.request_id.as_str()) {
        forget_preview_screen();
        return (AtBackground::Nothing, None);
    }
    let seen = (|| -> Result<(Option<i32>, Option<(String, String)>, String)> {
        let mut env = java(vm()?.attach_current_thread())?;
        let seen = java(env.with_local_frame(64, |env| {
            Ok::<_, jni::errors::Error>((|| {
                let state = preview.job_state(env)?;
                let package = java(java(env.call_method(
                    preview.activity.as_obj(),
                    "getPackageName",
                    "()Ljava/lang/String;",
                    &[],
                ))?
                .l())?;
                let package: String = java(env.get_string(&package.into()))?.into();
                let top = app_task_top(env, preview.activity.as_obj()).unwrap_or(None);
                Ok((state, top, package))
            })())
        }))?;
        if java(env.exception_check())? {
            java(env.exception_clear())?;
        }
        seen
    })();
    let (state, top, package) = match seen {
        Ok(seen) => seen,
        Err(error) => {
            tracing::warn!(%error, "Android print: could not read the preview at the background edge");
            (Some(1), None, String::new())
        }
    };
    let top = top.as_ref().map(|(package, class)| (package.as_str(), class.as_str()));
    let remembered = PREVIEW_SCREEN
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .filter(|(request_id, _, _)| *request_id == preview.request_id)
        .map(|(_, package, class)| (package, class));
    let screen = remembered.as_ref().map(|(package, class)| (package.as_str(), class.as_str()));
    let decision = at_background(true, state, top, &package, screen);
    match decision {
        AtBackground::Keep => {
            if !kept {
                set_kept(Some((preview.request_id.clone(), Instant::now())));
            }
            invalidate();
            set_shown(None);
            (decision, None)
        }
        AtBackground::Leave => {
            let preview = guard.take();
            set_kept(None);
            forget_preview_screen();
            drop(guard);
            invalidate();
            set_shown(None);
            if let Some(preview) = &preview {
                remove_file(&preview.file);
            }
            (decision, preview.map(|preview| (preview, remembered)))
        }
        AtBackground::Nothing => {
            forget_preview_screen();
            (decision, None)
        }
    }
}

/// Whether Android counts the app's process as seen (foreground or visible): true already when the app comes back, before
/// Shell's report of it reaches `lifecycle`.
fn app_visible(env: &mut JNIEnv<'_>) -> Result<bool> {
    let info = java(env.new_object("android/app/ActivityManager$RunningAppProcessInfo", "()V", &[]))?;
    java(env.call_static_method(
        "android/app/ActivityManager",
        "getMyMemoryState",
        "(Landroid/app/ActivityManager$RunningAppProcessInfo;)V",
        &[(&info).into()],
    ))?;
    let importance = java(java(env.get_field(&info, "importance", "I"))?.i())?;
    // RunningAppProcessInfo.IMPORTANCE_VISIBLE
    Ok(importance <= 200)
}

/// One of the app's tasks: its `ActivityManager.AppTask` and what its `RecentTaskInfo` says.
struct AppTask<'a> {
    task: JObject<'a>,
    id: i32,
    base: Option<String>,
    top: Option<(String, String)>,
}

fn app_tasks<'a>(env: &mut JNIEnv<'a>, activity: &JObject<'_>) -> Result<Vec<AppTask<'a>>> {
    let name = java(env.new_string("activity"))?;
    let manager = java(java(env.call_method(
        activity,
        "getSystemService",
        "(Ljava/lang/String;)Ljava/lang/Object;",
        &[JValue::Object(&name)],
    ))?
    .l())?;
    let list = java(java(env.call_method(&manager, "getAppTasks", "()Ljava/util/List;", &[]))?.l())?;
    let size = java(java(env.call_method(&list, "size", "()I", &[]))?.i())?;
    let mut tasks = Vec::new();
    for index in 0..size {
        let task = java(java(env.call_method(&list, "get", "(I)Ljava/lang/Object;", &[JValue::Int(index)]))?.l())?;
        let info = java(java(env.call_method(
            &task,
            "getTaskInfo",
            "()Landroid/app/ActivityManager$RecentTaskInfo;",
            &[],
        ))?
        .l())?;
        let id = java(java(env.get_field(&info, "taskId", "I"))?.i())?;
        let base = component(env, &info, "baseActivity")?.map(|(_, class)| class);
        let top = component(env, &info, "topActivity")?;
        tasks.push(AppTask { task, id, base, top });
    }
    Ok(tasks)
}

/// A `ComponentName` field of a `TaskInfo` as (package, class).
fn component(env: &mut JNIEnv<'_>, info: &JObject<'_>, field: &str) -> Result<Option<(String, String)>> {
    let name = java(java(env.get_field(info, field, "Landroid/content/ComponentName;"))?.l())?;
    if name.is_null() {
        return Ok(None);
    }
    let package = java(java(env.call_method(&name, "getPackageName", "()Ljava/lang/String;", &[]))?.l())?;
    let package: String = java(env.get_string(&package.into()))?.into();
    let class = java(java(env.call_method(&name, "getClassName", "()Ljava/lang/String;", &[]))?.l())?;
    let class: String = java(env.get_string(&class.into()))?.into();
    Ok(Some((package, class)))
}

/// The top Activity of the app's task that holds `activity`, as (package, class).
fn app_task_top(env: &mut JNIEnv<'_>, activity: &JObject<'_>) -> Result<Option<(String, String)>> {
    let activity_task = java(java(env.call_method(activity, "getTaskId", "()I", &[]))?.i())?;
    Ok(app_tasks(env, activity)?
        .into_iter()
        .find(|task| task.id == activity_task)
        .and_then(|task| task.top))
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
    settle_kept(Duration::ZERO, true)
}

/// The way back in (the app unlocked again): a kept preview the print framework is done with, or that stayed
/// unsubmitted past the limit, is disposed now if the watcher has not done it yet.
pub(crate) fn sweep_kept() -> impl Future<Output = ()> {
    settle_kept(KEPT_UNSUBMITTED_LIMIT, false)
}

fn settle_kept(limit: Duration, end_keep: bool) -> impl Future<Output = ()> {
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
                preview.dispose(env);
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

/// The app's private cache folder for print PDFs (`Context.getCacheDir()/ebirforms-print`).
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
            old.dispose(env);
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
        forget_preview_screen();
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
    enum Watch {
        Done,
        Stays,
        Grace,
    }
    let mut grace: Option<Instant> = None;
    loop {
        if blocking(|| std::thread::sleep(FINISH_POLL)).await.is_err() {
            return;
        }
        let ours = request_id.to_owned();
        let waited = grace.map(|since| since.elapsed());
        let done = ui(move |env| {
            let mut kept = PREVIEW
                .lock()
                .map_err(|_| "Android print state is poisoned.")?;
            let Some(preview) = kept.as_ref().filter(|preview| preview.request_id == ours) else {
                return Ok(Watch::Done);
            };
            let finished = preview.finished(env)?;
            let stays = match kept_since(&ours) {
                // Kept through a lock: until the framework is done, or as a close once it stays unsubmitted too long,
                // after a short grace if the app is back and a Save or print just pressed may still be writing.
                Some(since) => {
                    let state = preview.job_state(env)?;
                    if kept_preview_stays(finished, state, since, KEPT_UNSUBMITTED_LIMIT) {
                        true
                    } else {
                        let started = APP_STARTED.load(Ordering::SeqCst) || app_visible(env).unwrap_or(false);
                        if late_close_waits(started, finished, state, waited) {
                            return Ok(Watch::Grace);
                        }
                        false
                    }
                }
                None => !finished,
            };
            if stays {
                return Ok(Watch::Stays);
            }
            set_kept(None);
            if let Some(preview) = kept.take() {
                preview.dispose(env);
            }
            Ok(Watch::Done)
        })
        .await;
        match done {
            Ok(Watch::Done) => return,
            Ok(Watch::Stays) => grace = None,
            Ok(Watch::Grace) => {
                grace.get_or_insert_with(Instant::now);
            }
            Err(error) => {
                tracing::warn!(%error, "Android print: could not tell whether the preview finished");
                return;
            }
        }
    }
}
