//! Android print policy: which preview is dismissed (submitted jobs remain owned by the spooler), how long a preview kept
//! through a background lock stays, which paper the print attributes ask for, and what is cleared from the print cache.

use std::path::Path;
use std::time::Duration;

/// `PrintJobInfo.STATE_CREATED`: the system print preview is up and nothing was sent to a printer yet.
const STATE_CREATED: i32 = 1;
/// `PrintJobInfo.STATE_QUEUED`, `STATE_STARTED` and `STATE_BLOCKED`: the job is with the spooler and not done.
const STATE_QUEUED: i32 = 2;
const STATE_STARTED: i32 = 3;
const STATE_BLOCKED: i32 = 4;
/// `PrintJobInfo.STATE_COMPLETED`, `STATE_FAILED` and `STATE_CANCELED`: nothing reads the job's document any more.
const STATE_COMPLETED: i32 = 5;
const STATE_FAILED: i32 = 6;
const STATE_CANCELED: i32 = 7;

/// How long a preview kept through a background lock may stay unsubmitted (the system print UI still open, nothing handed
/// to a printer or to Save as PDF) before it is disposed as a close disposes it (`dispose_route`), counted from the first
/// keep: it closes the first time the app is started again past the limit (Android freezes an app soon after it goes to
/// the background, so nothing ends it there; Recents then shows the picker or the printer list, never the form).
pub(crate) const KEPT_UNSUBMITTED_LIMIT: Duration = Duration::from_secs(5 * 60);

/// A preview that is closed or replaced is cancelled only while it is still the unsubmitted preview. A job the person
/// already sent (queued, started, blocked, done, failed or cancelled) stays with the spooler.
pub(crate) fn should_dismiss(job_state: Option<i32>) -> bool {
    job_state == Some(STATE_CREATED)
}

/// Whether the job is over (completed, failed or cancelled), so nothing reads its PDF any more.
pub(crate) fn job_ended(job_state: Option<i32>) -> bool {
    matches!(job_state, Some(STATE_COMPLETED | STATE_FAILED | STATE_CANCELED))
}

/// Whether a lock that keeps the system print UI over the app keeps this preview: only the request the lock names, and
/// only while that request's system preview is the one shown, or is already the kept one (a second background switch from
/// the same system print UI keeps it as it is).
pub(crate) fn lock_keeps_preview(named: &str, preview: &str, shown: Option<&str>, already_kept: bool) -> bool {
    named == preview && (already_kept || shown == Some(named))
}

/// Whether a preview kept through a background lock stays for the print framework: it has not finished with the adapter,
/// and the job is either with the spooler (queued, started, blocked) or still unsubmitted within `limit` of the lock. A
/// finished, ended or unknown job goes. Any other lock asks with a zero limit: an unsubmitted kept preview goes at once.
pub(crate) fn kept_preview_stays(finished: bool, job_state: Option<i32>, since_lock: Duration, limit: Duration) -> bool {
    if finished {
        return false;
    }
    match job_state {
        Some(STATE_CREATED) => since_lock < limit,
        Some(STATE_QUEUED | STATE_STARTED | STATE_BLOCKED) => true,
        _ => false,
    }
}

/// How long the close of a kept preview past its limit waits, as the app comes back, for a Save as PDF or a print the
/// person has just pressed in the system print UI: the spooler is then still writing while the job reads unsubmitted, and
/// bringing the app forward would end its Activity mid-write.
pub(crate) const LATE_CLOSE_GRACE: Duration = Duration::from_millis(1500);

/// Whether the close of a kept preview past its limit (`kept_preview_stays` false) waits one more poll: only while the
/// app is started again, its job still unsubmitted and the framework not done, for at most `LATE_CLOSE_GRACE`
/// (`waited`: since the first such poll). A job that moves on is left to finish (`kept_preview_stays`); one still
/// unsubmitted after the grace ends with the app brought forward. In the background nothing waits: the task is removed.
pub(crate) fn late_close_waits(started: bool, finished: bool, job_state: Option<i32>, waited: Option<Duration>) -> bool {
    started && !finished && job_state == Some(STATE_CREATED) && waited.is_none_or(|waited| waited < LATE_CLOSE_GRACE)
}

/// The paper Android's print attributes ask for, from the sheet's size in points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Media {
    /// `MediaSize.ISO_A4`.
    A4Portrait,
    /// `MediaSize.ISO_A4.asLandscape()`.
    A4Landscape,
    /// A custom size, in thousandths of an inch.
    Custom { width_mils: i32, height_mils: i32 },
}

const A4_SHORT_PT: f64 = 595.28;
const A4_LONG_PT: f64 = 841.89;
const TOLERANCE_PT: f64 = 0.5;

pub(crate) fn media_for(width_pt: f64, height_pt: f64) -> Media {
    let near = |value: f64, target: f64| (value - target).abs() < TOLERANCE_PT;
    if near(width_pt, A4_SHORT_PT) && near(height_pt, A4_LONG_PT) {
        Media::A4Portrait
    } else if near(width_pt, A4_LONG_PT) && near(height_pt, A4_SHORT_PT) {
        Media::A4Landscape
    } else {
        Media::Custom {
            width_mils: (width_pt * 1000.0 / 72.0).round() as i32,
            height_mils: (height_pt * 1000.0 / 72.0).round() as i32,
        }
    }
}

/// The spooler's print preview Activity: the top of the app's task while the preview itself is in front.
pub(crate) const PRINT_ACTIVITY: &str = "com.android.printspooler.ui.PrintActivity";
/// The print spooler's package, and its screens that are the print UI's next screen rather than the preview: the printer
/// list and adding a printer (the spooler's other declared Activities).
const PRINT_SPOOLER: &str = "com.android.printspooler";
const PRINTER_SCREENS: [&str; 2] = [
    "com.android.printspooler.ui.SelectPrinterActivity",
    "com.android.printspooler.ui.AddPrinterActivity",
];

/// Whether `top` (package, class) is the print preview itself: `PRINT_ACTIVITY`, any of the spooler's screens but its
/// printer screens, or the preview's own Activity as remembered (`preview_screen_to_remember`).
fn is_preview_screen(top: (&str, &str), preview_screen: Option<(&str, &str)>) -> bool {
    let (package, class) = top;
    class == PRINT_ACTIVITY
        || (package == PRINT_SPOOLER && !PRINTER_SCREENS.contains(&class))
        || preview_screen == Some(top)
}

/// After a preview the person left was ended by bringing the app forward: whether the preview may still be what the
/// app's task shows (its screen on top, or the top unreadable), so the task is removed after all.
pub(crate) fn left_preview_still_up(top: Option<(&str, &str)>, preview_screen: Option<(&str, &str)>) -> bool {
    top.is_none_or(|top| is_preview_screen(top, preview_screen))
}

/// What the app's edge to the background does with its preview.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AtBackground {
    /// No preview of the app is up (or its job is over): the lock closes as before.
    Nothing,
    /// The system print UI's own next screen covers the app (Save as PDF's file picker, the printer list), or the job was
    /// already submitted: the preview stays with the print framework.
    Keep,
    /// The person left the preview itself (Home, Recents, screen off): it ends, and the app's task is removed.
    Leave,
}

/// `preview_up`: a preview of the app is shown or kept; `job_state`: its job's state; `top`: the top Activity of the
/// app's task as (package, class), when it could be read; `app_package`: the app's own package; `preview_screen`: the
/// preview's own Activity as remembered when the app first went inactive under it (`preview_screen_to_remember`), so a
/// preview Activity of another name than `PRINT_ACTIVITY` is left too.
pub(crate) fn at_background(
    preview_up: bool,
    job_state: Option<i32>,
    top: Option<(&str, &str)>,
    app_package: &str,
    preview_screen: Option<(&str, &str)>,
) -> AtBackground {
    if !preview_up || job_state.is_none() || job_ended(job_state) {
        return AtBackground::Nothing;
    }
    if !should_dismiss(job_state) {
        return AtBackground::Keep;
    }
    match top {
        Some(seen @ (package, _)) if package != app_package && !is_preview_screen(seen, preview_screen) => {
            AtBackground::Keep
        }
        _ => AtBackground::Leave,
    }
}

/// What to remember as the preview's own Activity, from the top of the app's task at the app's first edge from active to
/// inactive under a newly shown preview: only another app's Activity (the preview may not be up yet then, and the app's
/// own screen is never remembered).
pub(crate) fn preview_screen_to_remember<'a>(
    top: Option<(&'a str, &'a str)>,
    app_package: &str,
) -> Option<(&'a str, &'a str)> {
    top.filter(|(package, _)| *package != app_package)
}

/// How a preview ends.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum DisposeRoute {
    /// The job was submitted (or is over): the print framework finishes it; the PDF goes once nothing reads it.
    LeaveToFinish,
    /// Unsubmitted, the app started (in front, or under the translucent preview): the app's Activity comes forward with
    /// CLEAR_TOP, which finishes the spooler's screens, and the spooler cancels its own job.
    BringForward,
    /// Unsubmitted, the app in the background (where Android refuses that launch): the PDF is deleted and the app's task
    /// that holds the preview is removed, so nothing of it stays reachable from Recents.
    RemoveTask,
}

pub(crate) fn dispose_route(job_state: Option<i32>, app_started: bool) -> DisposeRoute {
    if !should_dismiss(job_state) {
        DisposeRoute::LeaveToFinish
    } else if app_started {
        DisposeRoute::BringForward
    } else {
        DisposeRoute::RemoveTask
    }
}

/// What the app's next start edge does with a preview whose task could not be removed from the background.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AtStartEdge {
    /// Still unsubmitted: bring the app forward now (the launch is allowed again), which ends the spooler's preview.
    BringForward,
    /// The job left the unsubmitted state (cancelled, finished, forgotten): nothing to end.
    Drop,
}

pub(crate) fn at_start_edge(job_state: Option<i32>) -> AtStartEdge {
    if should_dismiss(job_state) { AtStartEdge::BringForward } else { AtStartEdge::Drop }
}

/// One of the app's tasks as `ActivityManager.getAppTasks()` describes it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AppTaskSeen<'a> {
    pub(crate) id: i32,
    pub(crate) base: Option<&'a str>,
    pub(crate) top: Option<&'a str>,
}

/// The task to remove for a preview: the one its presenting Activity is in (`activity_task`), holding that Activity as its
/// base or the spooler's preview on top. Never another task of the app.
pub(crate) fn task_to_remove(tasks: &[AppTaskSeen<'_>], activity_task: i32, activity_class: &str) -> Option<usize> {
    tasks.iter().position(|task| {
        task.id == activity_task && (task.base == Some(activity_class) || task.top == Some(PRINT_ACTIVITY))
    })
}

/// Deletes every file in the print cache folder except `keep` (the PDF of a preview that is still up). A folder that does
/// not exist is already clear.
pub(crate) fn clear_print_cache(folder: &Path, keep: Option<&Path>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if Some(path.as_path()) != keep {
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_late_close_waits_briefly_only_for_an_unsubmitted_job_while_the_app_is_back() {
        let grace = LATE_CLOSE_GRACE;
        let just = Duration::from_millis(250);
        // The app is back and the job still reads unsubmitted: wait from the first poll until the grace is over.
        assert!(late_close_waits(true, false, Some(STATE_CREATED), None));
        assert!(late_close_waits(true, false, Some(STATE_CREATED), Some(just)));
        assert!(late_close_waits(true, false, Some(STATE_CREATED), Some(grace - just)));
        assert!(!late_close_waits(true, false, Some(STATE_CREATED), Some(grace)));
        // Done, moved on, ended or unreadable: nothing to wait for.
        assert!(!late_close_waits(true, true, Some(STATE_CREATED), None));
        for state in [STATE_QUEUED, STATE_STARTED, STATE_BLOCKED, STATE_COMPLETED, STATE_FAILED, STATE_CANCELED] {
            assert!(!late_close_waits(true, false, Some(state), None), "state {state}");
        }
        assert!(!late_close_waits(true, false, None, None));
        // In the background the close does not wait: the task is removed.
        assert!(!late_close_waits(false, false, Some(STATE_CREATED), None));
    }

    use super::{
        AppTaskSeen, AtBackground, AtStartEdge, DisposeRoute, KEPT_UNSUBMITTED_LIMIT, Media, PRINT_ACTIVITY, at_background,
        at_start_edge, clear_print_cache, dispose_route, job_ended, kept_preview_stays, lock_keeps_preview, media_for,
        should_dismiss, task_to_remove,
    };
    use super::{
        LATE_CLOSE_GRACE, left_preview_still_up, preview_screen_to_remember, STATE_BLOCKED, STATE_CANCELED, STATE_COMPLETED, STATE_CREATED, STATE_FAILED, STATE_QUEUED,
        STATE_STARTED, late_close_waits,
    };
    use std::time::Duration;

    const APP: &str = "com.longbridge.nsh.host";
    const PICKER: (&str, &str) = ("com.google.android.documentsui", "com.android.documentsui.picker.PickActivity");
    const PRINTERS: (&str, &str) = ("com.android.printspooler", "com.android.printspooler.ui.SelectPrinterActivity");
    const PREVIEW: (&str, &str) = ("com.android.printspooler", PRINT_ACTIVITY);
    const OURS: (&str, &str) = (APP, "com.longbridge.nsh.DevActivity");

    #[test]
    fn the_background_edge_keeps_only_what_the_print_ui_still_needs() {
        // The print UI's own next screen covers the app: kept.
        assert_eq!(at_background(true, Some(1), Some(PICKER), APP, None), AtBackground::Keep);
        assert_eq!(at_background(true, Some(1), Some(PRINTERS), APP, None), AtBackground::Keep);
        // The person left the preview itself (Home, Recents, screen off): it ends.
        assert_eq!(at_background(true, Some(1), Some(PREVIEW), APP, None), AtBackground::Leave);
        // Our own screen on top, or the top unreadable: nothing of the print UI to keep, so it ends too.
        assert_eq!(at_background(true, Some(1), Some(OURS), APP, None), AtBackground::Leave);
        assert_eq!(at_background(true, Some(1), None, APP, None), AtBackground::Leave);
        // A submitted job is left to finish, whatever is on top.
        for state in [2, 3, 4] {
            assert_eq!(at_background(true, Some(state), Some(PREVIEW), APP, None), AtBackground::Keep);
        }
        // Nothing up, a job that is over, or one the spooler forgot: nothing to decide.
        assert_eq!(at_background(false, Some(1), Some(PREVIEW), APP, None), AtBackground::Nothing);
        for state in [5, 6, 7] {
            assert_eq!(at_background(true, Some(state), Some(PREVIEW), APP, None), AtBackground::Nothing);
        }
        assert_eq!(at_background(true, None, Some(PREVIEW), APP, None), AtBackground::Nothing);
    }

    #[test]
    fn the_top_rule_leaves_the_preview_and_keeps_the_print_ui_s_next_screens() {
        const ADD_PRINTER: (&str, &str) = ("com.android.printspooler", "com.android.printspooler.ui.AddPrinterActivity");
        const SPOOLER_OTHER: (&str, &str) = ("com.android.printspooler", "com.android.printspooler.ui.PreviewV2Activity");
        const SERVICE: (&str, &str) = ("com.android.bips", "com.android.bips.ui.AddPrintersActivity");
        const REMEMBERED: (&str, &str) = ("com.vendor.print", "com.vendor.print.PreviewActivity");
        let rows: [((&str, &str), Option<(&str, &str)>, AtBackground); 12] = [
            (PREVIEW, None, AtBackground::Leave),
            (SPOOLER_OTHER, None, AtBackground::Leave),
            (PRINTERS, None, AtBackground::Keep),
            (ADD_PRINTER, None, AtBackground::Keep),
            (PICKER, None, AtBackground::Keep),
            (SERVICE, None, AtBackground::Keep),
            (REMEMBERED, None, AtBackground::Keep),
            (REMEMBERED, Some(REMEMBERED), AtBackground::Leave),
            (PICKER, Some(REMEMBERED), AtBackground::Keep),
            (PRINTERS, Some(REMEMBERED), AtBackground::Keep),
            (OURS, None, AtBackground::Leave),
            (OURS, Some(REMEMBERED), AtBackground::Leave),
        ];
        for (top, remembered, answer) in rows {
            assert_eq!(at_background(true, Some(1), Some(top), APP, remembered), answer, "top {top:?}, remembered {remembered:?}");
        }
        assert_eq!(at_background(true, Some(1), None, APP, Some(REMEMBERED)), AtBackground::Leave);
        // After a bring-forward, the preview may still be up while its screen or an unreadable top shows.
        assert!(left_preview_still_up(Some(PREVIEW), None));
        assert!(left_preview_still_up(Some(SPOOLER_OTHER), None));
        assert!(left_preview_still_up(Some(REMEMBERED), Some(REMEMBERED)));
        assert!(left_preview_still_up(None, None));
        assert!(!left_preview_still_up(Some(OURS), None));
        assert!(!left_preview_still_up(Some(PRINTERS), None));
        assert!(!left_preview_still_up(Some(PICKER), Some(REMEMBERED)));
    }

    #[test]
    fn a_preview_activity_of_another_name_is_left_once_remembered() {
        const OTHER_PREVIEW: (&str, &str) = ("com.vendor.printspooler", "com.vendor.printspooler.PreviewActivity");
        // Remembered when the app went inactive under the preview: leaving it ends the preview.
        assert_eq!(at_background(true, Some(1), Some(OTHER_PREVIEW), APP, Some(OTHER_PREVIEW)), AtBackground::Leave);
        // Another foreign screen on top is still the print UI's next screen: kept.
        assert_eq!(at_background(true, Some(1), Some(PICKER), APP, Some(OTHER_PREVIEW)), AtBackground::Keep);
        assert_eq!(at_background(true, Some(1), Some(PRINTERS), APP, Some(OTHER_PREVIEW)), AtBackground::Keep);
        // Nothing remembered: only PRINT_ACTIVITY counts as the preview.
        assert_eq!(at_background(true, Some(1), Some(OTHER_PREVIEW), APP, None), AtBackground::Keep);
        assert_eq!(at_background(true, Some(1), Some(PREVIEW), APP, None), AtBackground::Leave);
        // A submitted job is still left to finish.
        assert_eq!(at_background(true, Some(2), Some(OTHER_PREVIEW), APP, Some(OTHER_PREVIEW)), AtBackground::Keep);
        // Only another app's Activity is remembered, never the app's own screen or an unreadable top.
        assert_eq!(preview_screen_to_remember(Some(OTHER_PREVIEW), APP), Some(OTHER_PREVIEW));
        assert_eq!(preview_screen_to_remember(Some(PREVIEW), APP), Some(PREVIEW));
        assert_eq!(preview_screen_to_remember(Some(OURS), APP), None);
        assert_eq!(preview_screen_to_remember(None, APP), None);
    }

    #[test]
    fn an_unsubmitted_preview_ends_in_front_by_coming_forward_and_in_the_background_by_removing_the_task() {
        assert_eq!(dispose_route(Some(1), true), DisposeRoute::BringForward);
        assert_eq!(dispose_route(Some(1), false), DisposeRoute::RemoveTask);
        for state in [Some(2), Some(3), Some(4), Some(5), Some(6), Some(7), None] {
            assert_eq!(dispose_route(state, true), DisposeRoute::LeaveToFinish);
            assert_eq!(dispose_route(state, false), DisposeRoute::LeaveToFinish);
        }
    }

    #[test]
    fn a_task_that_could_not_be_removed_comes_back_at_the_next_start_edge_only_while_unsubmitted() {
        assert_eq!(at_start_edge(Some(1)), AtStartEdge::BringForward);
        for state in [Some(2), Some(3), Some(4), Some(5), Some(6), Some(7), None] {
            assert_eq!(at_start_edge(state), AtStartEdge::Drop);
        }
    }

    #[test]
    fn only_the_task_holding_the_preview_is_removed() {
        let ours = OURS.1;
        let tasks = [
            AppTaskSeen { id: 41, base: Some(ours), top: Some(ours) },
            AppTaskSeen { id: 42, base: Some(ours), top: Some(PRINT_ACTIVITY) },
            AppTaskSeen { id: 43, base: Some(ours), top: Some(PICKER.1) },
        ];
        // The preview's Activity is in task 42: that one, never 41.
        assert_eq!(task_to_remove(&tasks, 42, ours), Some(1));
        // The picker on top of the preview's task (the deadline): matched by its base.
        assert_eq!(task_to_remove(&tasks, 43, ours), Some(2));
        // The Activity's task is not among the app's tasks: nothing is removed.
        assert_eq!(task_to_remove(&tasks, 44, ours), None);
        // Same id but neither our Activity at its base nor the preview on top: not ours to remove.
        let other = [AppTaskSeen { id: 42, base: Some("com.example.Other"), top: Some(PICKER.1) }];
        assert_eq!(task_to_remove(&other, 42, ours), None);
        // The preview on top is enough when the base cannot be read.
        let no_base = [AppTaskSeen { id: 42, base: None, top: Some(PRINT_ACTIVITY) }];
        assert_eq!(task_to_remove(&no_base, 42, ours), Some(0));
    }

    #[test]
    fn clearing_the_print_cache_keeps_only_the_preview_still_up() {
        let folder = std::env::temp_dir().join(format!("ebirforms-print-clear-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let left = folder.join("print-111-1.pdf");
        let older = folder.join("print-111-2.pdf");
        let up = folder.join("print-222-1.pdf");
        for file in [&left, &older, &up] {
            std::fs::write(file, b"%PDF-1.7").unwrap();
        }
        clear_print_cache(&folder, Some(&up));
        assert!(!left.exists() && !older.exists());
        assert!(up.exists());
        // At app start nothing is up: the folder ends empty.
        clear_print_cache(&folder, None);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        // No folder yet (the first print has not run): nothing to do.
        std::fs::remove_dir_all(&folder).unwrap();
        clear_print_cache(&folder, None);
        assert!(!folder.exists());
    }

    const JOB_STATES: [(&str, i32); 7] = [
        ("created", 1),
        ("queued", 2),
        ("started", 3),
        ("blocked", 4),
        ("completed", 5),
        ("failed", 6),
        ("cancelled", 7),
    ];

    #[test]
    fn only_the_unsubmitted_preview_is_dismissed() {
        for (name, state) in JOB_STATES {
            assert_eq!(should_dismiss(Some(state)), state == 1, "{name}");
        }
    }

    #[test]
    fn a_preview_kept_through_a_lock_stays_only_while_the_print_framework_needs_it() {
        let limit = KEPT_UNSUBMITTED_LIMIT;
        let within = limit - Duration::from_secs(1);
        // Unsubmitted (the system print UI still open): kept within the limit, disposed once it is reached.
        assert!(kept_preview_stays(false, Some(1), Duration::ZERO, limit));
        assert!(kept_preview_stays(false, Some(1), within, limit));
        assert!(!kept_preview_stays(false, Some(1), limit, limit));
        // Handed to a printer or to Save as PDF: left to finish, however long it takes.
        for state in [2, 3, 4] {
            assert!(kept_preview_stays(false, Some(state), limit * 10, limit), "state={state}");
        }
        // Over, unknown, or the framework finished with it: disposed.
        for state in [None, Some(5), Some(6), Some(7), Some(0), Some(8)] {
            assert!(!kept_preview_stays(false, state, Duration::ZERO, limit), "state={state:?}");
        }
        for (name, state) in JOB_STATES {
            assert!(!kept_preview_stays(true, Some(state), Duration::ZERO, limit), "{name}");
        }
        // Any other lock asks with a zero limit: an unsubmitted kept preview goes at once, a submitted one stays.
        assert!(!kept_preview_stays(false, Some(1), Duration::ZERO, Duration::ZERO));
        assert!(kept_preview_stays(false, Some(3), Duration::ZERO, Duration::ZERO));
    }

    #[test]
    fn the_unsubmitted_limit_is_five_minutes() {
        assert_eq!(KEPT_UNSUBMITTED_LIMIT, Duration::from_secs(300));
    }

    #[test]
    fn a_lock_keeps_only_the_shown_or_already_kept_preview_it_names() {
        assert!(lock_keeps_preview("request-1", "request-1", Some("request-1"), false));
        assert!(!lock_keeps_preview("request-1", "request-1", None, false));
        assert!(!lock_keeps_preview("request-1", "request-2", Some("request-1"), false));
        assert!(!lock_keeps_preview("request-1", "request-2", Some("request-2"), false));
        assert!(!lock_keeps_preview("request-2", "request-1", Some("request-1"), false));
        // Asked again for the kept preview (no longer the shown one): it stays.
        assert!(lock_keeps_preview("request-1", "request-1", None, true));
        assert!(!lock_keeps_preview("request-2", "request-1", None, true));
    }

    #[test]
    fn only_completed_failed_or_cancelled_jobs_are_over() {
        for (name, state) in JOB_STATES {
            assert_eq!(job_ended(Some(state)), state >= 5, "{name}");
        }
        assert!(!job_ended(None));
    }

    #[test]
    fn missing_or_unknown_jobs_are_left_alone() {
        for state in [None, Some(-1), Some(0), Some(8), Some(i32::MAX)] {
            assert!(!should_dismiss(state), "state={state:?}");
        }
    }

    #[test]
    fn a4_in_either_orientation_uses_the_standard_paper() {
        assert_eq!(media_for(595.28, 841.89), Media::A4Portrait);
        assert_eq!(media_for(841.89, 595.28), Media::A4Landscape);
        assert_eq!(media_for(595.0, 842.0), Media::A4Portrait);
        assert_eq!(media_for(842.0, 595.0), Media::A4Landscape);
    }

    #[test]
    fn other_sizes_are_custom_in_mils() {
        assert_eq!(
            media_for(612.0, 936.0),
            Media::Custom {
                width_mils: 8500,
                height_mils: 13000
            }
        );
        assert_eq!(
            media_for(936.0, 612.0),
            Media::Custom {
                width_mils: 13000,
                height_mils: 8500
            }
        );
        assert_eq!(
            media_for(595.28, 900.0),
            Media::Custom {
                width_mils: 8268,
                height_mils: 12500
            }
        );
    }
}
