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
/// to a printer or to Save as PDF) before it is disposed as a close disposes it: cancelled, its PDF deleted.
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
    use super::{
        KEPT_UNSUBMITTED_LIMIT, Media, clear_print_cache, job_ended, kept_preview_stays, lock_keeps_preview, media_for,
        should_dismiss,
    };
    use std::time::Duration;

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
