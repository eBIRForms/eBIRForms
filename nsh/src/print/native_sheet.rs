//! The one system print sheet (iOS's `UIPrintInteractionController` is a shared singleton): at most one sheet is
//! open, and each gets exactly one answer, from whichever comes first of UIKit's completion, a programmatic dismiss
//! (lock, sign-out, leaving the return) or a newer sheet replacing it. Plain Rust, so the host tests cover it; the
//! UIKit calls are `ios_print`'s.

use std::sync::mpsc;
use std::time::{Duration, Instant};

/// What a sheet answers its waiter: `Ok(true)` printed (or shared), `Ok(false)` cancelled or taken down,
/// `Err` a sentence from the system.
pub(super) type Answer = Result<bool, String>;

/// One open sheet.
struct Open {
    ticket: u64,
    request_id: String,
    shown: bool,
    answer: mpsc::Sender<Answer>,
}

/// The sheet slot. Tickets tell a late UIKit callback for a replaced sheet from the current one's.
pub(super) struct NativeSheet {
    open: Option<Open>,
    next_ticket: u64,
}

impl NativeSheet {
    pub(super) const fn new() -> Self {
        Self {
            open: None,
            next_ticket: 1,
        }
    }

    /// Starts the sheet of `request_id` and returns its ticket and the receiver of its one answer. A sheet still
    /// open is answered as taken down (`Ok(false)`) first: one sheet at a time, the newest wins.
    pub(super) fn begin(&mut self, request_id: &str) -> (u64, mpsc::Receiver<Answer>) {
        self.finish(None, Ok(false));
        let ticket = self.next_ticket;
        self.next_ticket += 1;
        let (answer, receiver) = mpsc::channel();
        self.open = Some(Open {
            ticket,
            request_id: request_id.to_owned(),
            shown: false,
            answer,
        });
        (ticket, receiver)
    }

    /// The system put the sheet of `ticket` on screen. False when that sheet was already answered (a lock or a newer
    /// sheet came first): the caller must take the sheet down again, since nobody waits for it.
    pub(super) fn shown(&mut self, ticket: u64) -> bool {
        match &mut self.open {
            Some(open) if open.ticket == ticket => {
                open.shown = true;
                true
            }
            _ => false,
        }
    }

    /// Answers the sheet of `ticket` (or, with `None`, whichever sheet is open) and frees the slot. True when this
    /// call answered it; a second answer for the same sheet does nothing.
    pub(super) fn finish(&mut self, ticket: Option<u64>, answer: Answer) -> bool {
        if !self
            .open
            .as_ref()
            .is_some_and(|open| ticket.is_none_or(|ticket| open.ticket == ticket))
        {
            return false;
        }
        let open = self.open.take().expect("checked above");
        let _ = open.answer.send(answer);
        true
    }

    /// Whether the sheet of `ticket` still waits for its answer: false once a lock, a newer sheet or UIKit answered it,
    /// and then it must not come up at all.
    pub(super) fn is_current(&self, ticket: u64) -> bool {
        self.open.as_ref().is_some_and(|open| open.ticket == ticket)
    }

    /// Whether a sheet is on screen: `request_id`'s, or with `None`, any.
    pub(super) fn is_shown(&self, request_id: Option<&str>) -> bool {
        self.open
            .as_ref()
            .is_some_and(|open| open.shown && request_id.is_none_or(|id| open.request_id == id))
    }
}

/// UIKit's completion turned into the sheet's answer: an error is the system's sentence; otherwise `completed`
/// (false when the person pressed Cancel or swiped the sheet away).
pub(super) fn completion_answer(completed: bool, error: Option<String>) -> Answer {
    match error {
        Some(error) => Err(error),
        None => Ok(completed),
    }
}

/// How the sheet comes up. UIKit's `presentAnimated:` is the iPhone sheet; on an iPad the print UI is a popover
/// anchored in a view (`presentFromRect:inView:animated:`).
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Presentation {
    Sheet,
    Popover,
}

/// `UIUserInterfaceIdiomPad`.
const IDIOM_PAD: isize = 1;

/// The presentation for the device's `UIUserInterfaceIdiom`.
pub(super) fn presentation_for(idiom: isize) -> Presentation {
    if idiom == IDIOM_PAD {
        Presentation::Popover
    } else {
        Presentation::Sheet
    }
}

/// How long UIKit needs after a sheet is taken down before it presents the next one: a sheet presented sooner is
/// refused or closed at once while the old one is still being torn down.
pub(super) const SETTLE: Duration = Duration::from_millis(600);

/// How many times a sheet is presented before it is answered with an error: UIKit can refuse a presentation for
/// more than one settle time after the last sheet came down, so a refused one is tried again a settle time later.
pub(super) const PRESENT_ATTEMPTS: u32 = 5;

/// How long a sheet waits before it is presented, given when a sheet last came down (`None`: none has).
pub(super) fn settle_delay(last_take_down: Option<Instant>, now: Instant) -> Option<Duration> {
    let since = now.saturating_duration_since(last_take_down?);
    SETTLE.checked_sub(since).filter(|left| !left.is_zero())
}

/// The paper the sheet asks the printer for, in points: the committed sheet's A4, so a printer that defaults to
/// US Letter does not scale or clip the return.
pub(super) fn paper_size_pt() -> (f64, f64) {
    (bir_sheet::PAPER_WIDTH_PT, bir_sheet::PAPER_HEIGHT_PT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_sheet_gets_exactly_one_answer() {
        let mut slot = NativeSheet::new();
        let (ticket, answer) = slot.begin("a");
        assert!(slot.shown(ticket));
        assert!(slot.finish(Some(ticket), Ok(true)));
        assert!(
            !slot.finish(Some(ticket), Ok(false)),
            "a second answer is ignored"
        );
        assert!(
            !slot.finish(None, Ok(false)),
            "an empty slot answers nothing"
        );
        assert_eq!(answer.recv(), Ok(Ok(true)));
        assert!(
            answer.recv().is_err(),
            "the waiter hears once, then the channel is closed"
        );
    }

    #[test]
    fn a_programmatic_dismiss_answers_the_open_sheet_and_frees_the_slot() {
        let mut slot = NativeSheet::new();
        let (ticket, answer) = slot.begin("a");
        slot.shown(ticket);
        assert!(slot.is_shown(Some("a")));
        assert!(slot.finish(None, Ok(false)));
        assert_eq!(answer.recv(), Ok(Ok(false)));
        assert!(!slot.is_shown(None), "a lock leaves no sheet tracked as up");
        assert!(
            !slot.finish(Some(ticket), Ok(true)),
            "UIKit's late completion changes nothing"
        );
    }

    #[test]
    fn a_newer_sheet_answers_the_older_one_and_late_callbacks_stay_with_their_own_sheet() {
        let mut slot = NativeSheet::new();
        let (old, old_answer) = slot.begin("a");
        slot.shown(old);
        let (new, new_answer) = slot.begin("b");
        assert_ne!(old, new);
        assert_eq!(
            old_answer.recv(),
            Ok(Ok(false)),
            "the replaced sheet's waiter is released"
        );
        assert!(
            !slot.shown(old),
            "the old sheet must be taken down if it shows late"
        );
        assert!(
            !slot.finish(Some(old), Ok(true)),
            "the old sheet's completion cannot answer the new one"
        );
        assert!(!slot.is_shown(Some("b")), "not shown until UIKit says so");
        assert!(slot.shown(new));
        assert!(slot.is_shown(Some("b")) && !slot.is_shown(Some("a")));
        assert!(slot.finish(Some(new), Ok(true)));
        assert_eq!(new_answer.recv(), Ok(Ok(true)));
    }

    #[test]
    fn a_sheet_answered_before_it_showed_must_come_down() {
        let mut slot = NativeSheet::new();
        let (ticket, answer) = slot.begin("a");
        assert!(
            slot.finish(None, Ok(false)),
            "a lock while the sheet was coming up"
        );
        assert_eq!(answer.recv(), Ok(Ok(false)));
        assert!(!slot.shown(ticket));
        assert!(!slot.is_shown(None));
    }

    #[test]
    fn cancel_answers_false_and_an_error_is_the_systems_sentence() {
        assert_eq!(completion_answer(true, None), Ok(true));
        assert_eq!(completion_answer(false, None), Ok(false));
        assert_eq!(
            completion_answer(false, Some("No printer".into())),
            Err("No printer".into())
        );
    }

    #[test]
    fn an_ipad_gets_the_popover_and_every_other_idiom_the_sheet() {
        assert_eq!(presentation_for(1), Presentation::Popover);
        assert_eq!(presentation_for(0), Presentation::Sheet);
        assert_eq!(presentation_for(-1), Presentation::Sheet);
    }

    #[test]
    fn the_sheet_asks_for_a4() {
        let (width, height) = paper_size_pt();
        let mm = |pt: f64| pt * 25.4 / 72.0;
        assert!((mm(width) - 210.0).abs() < 0.01, "{width} pt");
        assert!((mm(height) - 297.0).abs() < 0.01, "{height} pt");
    }

    #[test]
    fn only_the_newest_unanswered_sheet_is_current() {
        let mut sheet = NativeSheet::new();
        let (first, _a) = sheet.begin("request-a");
        assert!(sheet.is_current(first));
        let (second, _b) = sheet.begin("request-b");
        assert!(!sheet.is_current(first));
        assert!(sheet.is_current(second));
        sheet.finish(None, Ok(false));
        assert!(!sheet.is_current(second));
    }

    #[test]
    fn a_sheet_waits_out_the_rest_of_the_settle_time_after_one_came_down() {
        let now = Instant::now();
        assert_eq!(settle_delay(None, now), None);
        assert_eq!(settle_delay(Some(now), now), Some(SETTLE));
        assert_eq!(
            settle_delay(Some(now), now + Duration::from_millis(200)),
            Some(SETTLE - Duration::from_millis(200))
        );
        assert_eq!(settle_delay(Some(now), now + SETTLE), None);
        assert_eq!(settle_delay(Some(now), now + SETTLE * 2), None);
    }
}
