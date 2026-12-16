//! Android print policy: which preview is dismissed (submitted jobs remain owned by the spooler), and which paper the
//! print attributes ask for.

/// `PrintJobInfo.STATE_CREATED`: the system print preview is up and nothing was sent to a printer yet.
const STATE_CREATED: i32 = 1;

/// A preview that is closed or replaced is cancelled only while it is still the unsubmitted preview. A job the person
/// already sent (queued, started, blocked, done, failed or cancelled) stays with the spooler.
pub(crate) fn should_dismiss(job_state: Option<i32>) -> bool {
    job_state == Some(STATE_CREATED)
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

#[cfg(test)]
mod tests {
    use super::{Media, media_for, should_dismiss};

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
