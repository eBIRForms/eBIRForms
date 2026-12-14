//! Windows half of `os_login`: Windows Hello through `UserConsentVerifier`, with the prompt owned by the app's window.
//!
//! PLAN.md §E.3 and OS-LOGIN-INTERFACE.md "Windows details":
//! - Availability first. Only `Available` gives `WindowsHello`, and only `Available` at the moment of the request
//!   prompts. Asking without it can hang (robius-authentication's own note).
//! - The prompt's owner is the app's window, found without the kit (`lock_window`). No window, no prompt.
//! - Never a password box. Where Hello is not set up the answer is `None` / `Unavailable`, and the caller's page
//!   shows its own path (the support sentence on the legacy unlock).
//! - Each call runs on the caller's own fresh thread in the multithreaded apartment. A thread that is already
//!   single-threaded (STA) answers `None` / `Unavailable` without touching WinRT: blocking on an IAsyncOperation
//!   there, with no message pump, can hang.
//!
//! The rules that need no OS (`pick_window`, `map_result`, `decide`) are plain functions over plain values, tested on
//! every OS. The OS calls are in `os` below, Windows only.

#[cfg(windows)]
use super::OwnerCheck;
use super::OwnerCheckResult;

/// The window class of every NSH window (nsh-platform-windows `window.rs`).
const NSH_WINDOW_CLASS: &str = "NshWindow";

/// One top-level window as `lock_window` sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct WindowRecord {
    hwnd: isize,
    pid: u32,
    class: String,
    visible: bool,
    /// It has an owner window (a dialog, a panel). The app's own main window has none.
    owned: bool,
    /// Its title, read only for our own NSH windows (empty for every other window).
    title: String,
}

/// Which window owns the prompt (§E.3 point 2). A candidate is ours, an NSH window, visible, unowned, and titled
/// exactly `expected_title` (the main window's; the print preview is also an unowned NshWindow, titled with the
/// taxpayer, and must never own the sheet):
/// - the foreground window, when it is a candidate;
/// - otherwise our one candidate, only when exactly one matches;
/// - otherwise none, and the caller does not prompt.
fn pick_window(
    foreground: Option<&WindowRecord>,
    all: &[WindowRecord],
    our_pid: u32,
    expected_title: &str,
) -> Option<isize> {
    let candidate = |window: &WindowRecord| {
        window.pid == our_pid
            && window.class == NSH_WINDOW_CLASS
            && window.visible
            && !window.owned
            && window.title == expected_title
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

// `UserConsentVerifierAvailability` and `UserConsentVerificationResult` values (Windows.Security.Credentials.UI),
// as plain numbers so the rules below are tested off Windows too. A Windows test checks them against the crate.
#[allow(dead_code)] // the value is shared with the cross-platform mapping tests; only Windows calls it in production
const AVAILABLE: i32 = 0;
const VERIFIED: i32 = 0;
const RETRIES_EXHAUSTED: i32 = 5;
const CANCELED: i32 = 6;

// `WTSINFOEX_LEVEL1_W.SessionFlags` values. Lock is zero in the API; the names keep that surprising value explicit.
const SESSION_FLAG_LOCKED: i32 = 0;
#[cfg(test)]
const SESSION_FLAG_UNLOCKED: i32 = 1;
#[cfg(test)]
const SESSION_FLAG_UNKNOWN: i32 = -1;

/// Whether the session information says this session is locked. Unknown is not a lock: a minimise must never lock.
fn session_info_locks(session_flags: i32) -> bool {
    session_flags == SESSION_FLAG_LOCKED
}

// `WM_WTSSESSION_CHANGE` events. The app window already receives them for the kit; the small subclass below remembers
// the same state for this module because the pinned kit exposes it only as the ambiguous background lifecycle.
const SESSION_LOCK_MESSAGE: u32 = 7;
const SESSION_UNLOCK_MESSAGE: u32 = 8;

/// The lock state a session-change message sets, or `None` for a session event that is neither lock nor unlock.
fn session_message_locks(event: u32) -> Option<bool> {
    match event {
        SESSION_LOCK_MESSAGE => Some(true),
        SESSION_UNLOCK_MESSAGE => Some(false),
        _ => None,
    }
}

/// One verification result as the page's answer. `DeviceBusy`, `DeviceNotPresent`, `NotConfiguredForUser`,
/// `DisabledByPolicy` and anything unknown are `Unavailable`: the PIN or the page's own path stays.
fn map_result(result: i32) -> OwnerCheckResult {
    match result {
        VERIFIED => OwnerCheckResult::Verified,
        CANCELED => OwnerCheckResult::Cancelled,
        RETRIES_EXHAUSTED => OwnerCheckResult::LockedOut,
        _ => OwnerCheckResult::Unavailable,
    }
}

/// The order of one `prove_owner`, apart from the OS: availability, then the window, then the prompt. "Not
/// available" and "no window" never reach `ask`.
fn decide(
    available: impl FnOnce() -> bool,
    window: impl FnOnce() -> Option<isize>,
    ask: impl FnOnce(isize) -> OwnerCheckResult,
) -> OwnerCheckResult {
    if !available() {
        return OwnerCheckResult::Unavailable;
    }
    match window() {
        Some(hwnd) => ask(hwnd),
        None => OwnerCheckResult::Unavailable,
    }
}

#[cfg(windows)]
pub(super) fn owner_check() -> OwnerCheck {
    match os::Apartment::enter() {
        Some(_apartment) if os::hello_available() => OwnerCheck::WindowsHello,
        _ => OwnerCheck::None,
    }
}

#[cfg(windows)]
pub(super) fn prove_owner(reason: &str, window_title: &str) -> OwnerCheckResult {
    let Some(_apartment) = os::Apartment::enter() else {
        return OwnerCheckResult::Unavailable;
    };
    decide(
        os::hello_available,
        || os::lock_window(window_title),
        |hwnd| os::request(hwnd, reason),
    )
}

/// Counts Windows session lock and unlock transitions for the desktop shell's shared screen-lock poll. Lock and unlock both
/// count, as on macOS: a notice missed while the screen was down must never leave filing data visible when the person comes back.
#[cfg(windows)]
pub(super) fn screen_lock_count() -> u64 {
    os::screen_lock_count(super::APP_WINDOW_TITLE)
}

/// The one start of the session-lock watch, on the main thread, asked of the desktop shell when it mounts
/// (`Desktop.start_session_watch`): never from the 250 ms poll, which has no reactive runtime for the queue.
#[cfg(windows)]
pub(crate) fn install_session_watch_on_main_thread() {
    os::install_session_watch_on_main_thread(super::APP_WINDOW_TITLE)
}

/// One counted transition. The first read is the baseline, as `screenLockLocks` answers on the TypeScript side.
fn screen_lock_count_step(count: u64, before: Option<bool>, locked: bool) -> (u64, bool) {
    (
        count + u64::from(before.is_some_and(|was| was != locked)),
        locked,
    )
}

#[cfg(windows)]
static SCREEN_LOCK_STATE: std::sync::Mutex<(Option<bool>, u64)> = std::sync::Mutex::new((None, 0));

#[cfg(windows)]
fn note_screen_lock_query(locked: bool) -> u64 {
    let mut state = SCREEN_LOCK_STATE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (count, now) = screen_lock_count_step(state.1, state.0, locked);
    *state = (Some(now), count);
    count
}

fn screen_lock_event_step(count: u64, locked: bool) -> (u64, bool) {
    (count + 1, locked)
}

#[cfg(windows)]
fn note_screen_lock_event(locked: bool) -> u64 {
    let mut state = SCREEN_LOCK_STATE
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (count, now) = screen_lock_event_step(state.1, locked);
    *state = (Some(now), count);
    count
}

#[cfg(windows)]
fn current_screen_lock_count() -> u64 {
    SCREEN_LOCK_STATE
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .1
}

/// Twenty timer ticks of 250 ms are about five seconds of failed retries: the one silence warning is due
/// from there on. The warned-once flag in the caller makes it exactly one line; retries then continue quietly.
/// A plain rule, tested on every OS like the other window/session mappings here.
#[allow(dead_code)] // the cross-platform tests share it; only Windows calls it in production
fn silence_warn_due(failures: u32) -> bool {
    failures >= 20
}

#[cfg(windows)]
mod os {
    use ::windows::Security::Credentials::UI::{
        UserConsentVerificationResult, UserConsentVerifier,
    };
    use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use ::windows::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSFreeMemory, WTSINFOEXW,
        WTSQuerySessionInformationW, WTSSessionInfoEx,
    };
    use ::windows::Win32::System::Threading::GetCurrentProcessId;
    use ::windows::Win32::System::WinRT::{
        IUserConsentVerifierInterop, RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
    };
    use ::windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
    use ::windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetClassNameW, GetForegroundWindow, GetWindow,
        GetWindowThreadProcessId, InternalGetWindowText, IsWindowVisible, KillTimer, SetTimer,
        WM_NCDESTROY, WM_WTSSESSION_CHANGE,
    };
    use ::windows::core::{BOOL, HSTRING, PWSTR, factory};
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering};
    use windows_future::IAsyncOperation;

    use super::{
        AVAILABLE, NSH_WINDOW_CLASS, OwnerCheckResult, WindowRecord, map_result, pick_window,
    };

    /// This thread in the multithreaded apartment for the life of the value. `None` when the thread is already
    /// single-threaded (`RPC_E_CHANGED_MODE`) or WinRT cannot start: the caller then answers without WinRT.
    /// Not `Send`: it must be dropped on the thread that entered.
    pub(super) struct Apartment(std::marker::PhantomData<*const ()>);

    impl Apartment {
        pub(super) fn enter() -> Option<Self> {
            // SAFETY: RoInitialize on the calling thread; every success (S_OK or S_FALSE) is balanced by the Drop.
            match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
                Ok(()) => Some(Self(std::marker::PhantomData)),
                Err(error) => {
                    tracing::warn!(code = ?error.code(), "os_login: no multithreaded apartment on this thread");
                    None
                }
            }
        }
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: balances the successful RoInitialize in `enter`, on the same thread (the value is not Send).
            unsafe { RoUninitialize() };
        }
    }

    /// `CheckAvailabilityAsync` answered `Available`. Any error is "not available".
    pub(super) fn hello_available() -> bool {
        UserConsentVerifier::CheckAvailabilityAsync()
            .and_then(|operation| operation.join())
            .is_ok_and(|availability| availability.0 == AVAILABLE)
    }

    const SESSION_SUBCLASS: usize = 0x4549_5231;
    static SESSION_WATCH_HWND: AtomicIsize = AtomicIsize::new(0);
    static SESSION_WATCH_QUEUED: AtomicBool = AtomicBool::new(false);

    /// The shared count of session lock/unlock transitions. The window's own session-change notification is the event
    /// source; this poll-side read is also a transition fallback before the window is found or if a message is missed.
    pub(super) fn screen_lock_count(_expected_title: &str) -> u64 {
        if let Some(locked) = query_screen_locked() {
            super::note_screen_lock_query(locked)
        } else {
            super::current_screen_lock_count()
        }
    }

    /// Installs the session-message subclass on the main thread: the desktop shell asks for it when it mounts
    /// (`Desktop.start_session_watch`), never from the 250 ms poll — the kit's main-thread queue needs a reactive
    /// runtime the poll does not have. A window can be subclassed only on its own UI thread, which the main thread
    /// is. The shell's mount runs before the window is visible, so a plain Windows timer on this same thread —
    /// no reactive runtime — retries until the window is there, then kills itself. Minimised and covered windows
    /// are still visible top-level windows.
    pub(super) fn install_session_watch_on_main_thread(expected_title: &str) {
        if SESSION_WATCH_HWND.load(Ordering::SeqCst) != 0
            || try_install(expected_title) == WatchInstall::OnTheWindow
        {
            return;
        }
        if SESSION_WATCH_QUEUED.swap(true, Ordering::SeqCst) {
            return;
        }
        // SAFETY: the caller is the main thread, so the timer and its proc run on this thread's message loop;
        // the proc only retries the install and kills the timer, and the timer id is stored before the loop
        // can fire it. KillTimer at process end is not needed: the timer dies with the thread.
        let timer = unsafe { SetTimer(None, 0, 250, Some(session_watch_timer_proc)) };
        if timer == 0 {
            tracing::warn!("os_login: the session watch could not arm its retry timer");
            SESSION_WATCH_QUEUED.store(false, Ordering::SeqCst);
        } else {
            SESSION_WATCH_TIMER.store(timer, Ordering::SeqCst);
        }
    }

    static SESSION_WATCH_TIMER: AtomicUsize = AtomicUsize::new(0);
    static SESSION_WATCH_FAILURES: AtomicU32 = AtomicU32::new(0);
    static SESSION_WATCH_WARNED: AtomicBool = AtomicBool::new(false);

    /// The retry timer's proc, on the main thread: one install attempt per tick until the window is subclassed,
    /// then the timer kills itself. `DefWindowProc` territory is untouched: this never touches the window's messages.
    unsafe extern "system" fn session_watch_timer_proc(
        _hwnd: HWND,
        _msg: u32,
        _id: usize,
        _time: u32,
    ) {
        if SESSION_WATCH_HWND.load(Ordering::SeqCst) == 0 {
            let outcome = try_install(crate::os_login::APP_WINDOW_TITLE);
            if outcome != WatchInstall::OnTheWindow {
                let failures = SESSION_WATCH_FAILURES.fetch_add(1, Ordering::SeqCst) + 1;
                if super::silence_warn_due(failures)
                    && !SESSION_WATCH_WARNED.swap(true, Ordering::SeqCst)
                {
                    let reason = match outcome {
                        WatchInstall::NoWindow => "there is no eBIRForms window yet",
                        WatchInstall::Refused => "Windows refused the subclass",
                        WatchInstall::OnTheWindow => unreachable!(),
                    };
                    tracing::warn!(
                        "os_login: the session watch is still not on the window after five seconds: {reason}"
                    );
                }
                return;
            }
        }
        let timer = SESSION_WATCH_TIMER.swap(0, Ordering::SeqCst);
        if timer != 0 {
            // SAFETY: the id of a timer this thread set; killing it twice is a harmless false.
            unsafe {
                let _ = KillTimer(None, timer);
            };
        }
        SESSION_WATCH_QUEUED.store(false, Ordering::SeqCst);
    }

    /// What one install attempt found. The two failures speak differently in the one silence warning.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum WatchInstall {
        OnTheWindow,
        NoWindow,
        Refused,
    }

    /// One install attempt.
    fn try_install(expected_title: &str) -> WatchInstall {
        let Some(hwnd) = lock_window(expected_title) else {
            return WatchInstall::NoWindow;
        };
        let hwnd = HWND(hwnd as *mut _);
        // SAFETY: this is the window's own UI thread; the subclass removes itself at WM_NCDESTROY and otherwise
        // only records the lock bit before deferring to the window's previous handling.
        let installed =
            unsafe { SetWindowSubclass(hwnd, Some(session_lock_proc), SESSION_SUBCLASS, 0) }
                .as_bool();
        if installed {
            SESSION_WATCH_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
            tracing::info!("os_login: the session watch is on the window");
            WatchInstall::OnTheWindow
        } else {
            WatchInstall::Refused
        }
    }

    /// The main window's subclass: the kit's registration means the real session lock/unlock notification reaches this
    /// window; this only counts that bit for the desktop poll and leaves every message to the kit's handling.
    unsafe extern "system" fn session_lock_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        id: usize,
        _: usize,
    ) -> LRESULT {
        if msg == WM_WTSSESSION_CHANGE {
            if let Some(locked) = super::session_message_locks(wparam.0 as u32) {
                super::note_screen_lock_event(locked);
            }
        }
        if msg == WM_NCDESTROY {
            SESSION_WATCH_HWND.store(0, Ordering::SeqCst);
            // SAFETY: removes the subclass this module installed, while the window is being destroyed.
            unsafe {
                let _ = RemoveWindowSubclass(hwnd, Some(session_lock_proc), id);
            }
        }
        // SAFETY: continues the window's previous subclass chain exactly as the kit's own subclasses do.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    /// This session's own `WTSSessionInfoEx` lock state. `None` means unknown, not unlocked: a failed query must never
    /// count as an unlock, and minimising alone must never lock.
    fn query_screen_locked() -> Option<bool> {
        let mut buffer = PWSTR::null();
        let mut bytes = 0u32;
        // SAFETY: the system allocates the buffer, freed before every return after a successful call; it holds a
        // WTSINFOEXW when the call succeeds with at least its size.
        unsafe {
            if WTSQuerySessionInformationW(
                Some(WTS_CURRENT_SERVER_HANDLE),
                WTS_CURRENT_SESSION,
                WTSSessionInfoEx,
                &mut buffer,
                &mut bytes,
            )
            .is_err()
                || buffer.is_null()
            {
                return None;
            }
            let mut locked = None;
            if bytes as usize >= std::mem::size_of::<WTSINFOEXW>() {
                let info = &*(buffer.0 as *const WTSINFOEXW);
                if info.Level == 1 {
                    locked = Some(super::session_info_locks(
                        info.Data.WTSInfoExLevel1.SessionFlags,
                    ));
                }
            }
            WTSFreeMemory(buffer.0 as *mut _);
            locked
        }
    }

    /// The Hello prompt, owned by `hwnd`, with `reason` as its text. Blocks until the person answers.
    pub(super) fn request(hwnd: isize, reason: &str) -> OwnerCheckResult {
        let asked =
            factory::<UserConsentVerifier, IUserConsentVerifierInterop>().and_then(|interop| {
                // SAFETY: a live top-level window handle of this process (from `lock_window`) and a valid HSTRING.
                let operation: IAsyncOperation<UserConsentVerificationResult> = unsafe {
                    interop.RequestVerificationForWindowAsync(
                        HWND(hwnd as *mut _),
                        &HSTRING::from(reason),
                    )
                }?;
                operation.join()
            });
        match asked {
            Ok(result) => map_result(result.0),
            Err(error) => {
                tracing::warn!(code = ?error.code(), "os_login: the Hello request failed");
                OwnerCheckResult::Unavailable
            }
        }
    }

    /// The app's window for the prompt, titled `expected_title`: the foreground window if it qualifies, else the one
    /// match of `EnumWindows`.
    pub(super) fn lock_window(expected_title: &str) -> Option<isize> {
        // SAFETY: plain queries.
        let our_pid = unsafe { GetCurrentProcessId() };
        let foreground = unsafe { GetForegroundWindow() };
        let foreground = (!foreground.is_invalid()).then(|| record(foreground, our_pid));
        let mut all = (our_pid, Vec::<WindowRecord>::new());
        // SAFETY: the callback only reads each window and pushes into `all`, which outlives the call.
        let _ = unsafe {
            EnumWindows(
                Some(collect),
                LPARAM(&mut all as *mut (u32, Vec<WindowRecord>) as isize),
            )
        };
        pick_window(foreground.as_ref(), &all.1, our_pid, expected_title)
    }

    unsafe extern "system" fn collect(hwnd: HWND, all: LPARAM) -> BOOL {
        // SAFETY: `all` is the `&mut (pid, Vec)` passed by `lock_window` for the duration of EnumWindows.
        let (our_pid, all) = unsafe { &mut *(all.0 as *mut (u32, Vec<WindowRecord>)) };
        all.push(record(hwnd, *our_pid));
        BOOL(1)
    }

    /// One window's record. Its title is read only when it is one of our NSH windows: another process's window is
    /// never asked for its text.
    fn record(hwnd: HWND, our_pid: u32) -> WindowRecord {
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
        let title = if pid == our_pid && class == NSH_WINDOW_CLASS {
            let mut text = [0u16; 256];
            // InternalGetWindowText reads the stored title without a WM_GETTEXT round trip to the UI thread, so a busy
            // UI thread never holds this up.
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
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: u32 = 4242;
    const PREVIEW_TITLE: &str = "BIR Form 2551Q · Q4 2026 — Juana Santos";

    /// The main window's title, from the build (nsh.json `window.title`), never a copy of the string.
    fn main_title() -> &'static str {
        super::super::APP_WINDOW_TITLE
    }

    fn window(
        hwnd: isize,
        pid: u32,
        class: &str,
        visible: bool,
        owned: bool,
        title: &str,
    ) -> WindowRecord {
        WindowRecord {
            hwnd,
            pid,
            class: class.to_owned(),
            visible,
            owned,
            title: title.to_owned(),
        }
    }

    fn pick(foreground: Option<&WindowRecord>, all: &[WindowRecord]) -> Option<isize> {
        pick_window(foreground, all, OURS, main_title())
    }

    #[test]
    fn windows_handle_is_ours_or_none() {
        let main = window(10, OURS, NSH_WINDOW_CLASS, true, false, main_title());
        let other_app = window(20, 7, "Chrome_WidgetWin_1", true, false, "");
        let other_nsh = window(30, 7, NSH_WINDOW_CLASS, true, false, main_title());

        // The foreground window is ours: taken.
        assert_eq!(
            pick(Some(&main), &[main.clone(), other_app.clone()]),
            Some(10)
        );
        // The foreground window is another process's (even another eBIRForms): our one window from the list.
        assert_eq!(
            pick(Some(&other_app), &[other_app.clone(), main.clone()]),
            Some(10)
        );
        assert_eq!(
            pick(Some(&other_nsh), &[other_nsh.clone(), main.clone()]),
            Some(10)
        );
        // Two of ours that both qualify, neither in front: none.
        let second_main = window(11, OURS, NSH_WINDOW_CLASS, true, false, main_title());
        assert_eq!(pick(Some(&other_app), &[main.clone(), second_main]), None);
        // An owned window (a dialog of ours) and a hidden one are skipped, in front too.
        let dialog = window(12, OURS, NSH_WINDOW_CLASS, true, true, main_title());
        let hidden = window(13, OURS, NSH_WINDOW_CLASS, false, false, main_title());
        assert_eq!(
            pick(Some(&dialog), &[dialog.clone(), main.clone()]),
            Some(10)
        );
        assert_eq!(
            pick(Some(&hidden), &[hidden.clone(), main.clone()]),
            Some(10)
        );
        assert_eq!(pick(None, &[dialog, hidden, main.clone()]), Some(10));
        // Our process but not an NSH window: not taken.
        let ours_other_class = window(14, OURS, "#32770", true, false, main_title());
        assert_eq!(
            pick(
                Some(&ours_other_class),
                std::slice::from_ref(&ours_other_class)
            ),
            None
        );
        // Nothing: none.
        assert_eq!(pick(None, &[]), None);
        assert_eq!(
            pick(Some(&other_app), std::slice::from_ref(&other_app)),
            None
        );
    }

    /// The print preview is its own visible, unowned NshWindow, titled with the taxpayer (#398's window list,
    /// try/pin-save-panel-398 enumwin-pass-a.json). It never owns the sheet, in front or in the list.
    #[test]
    fn a_preview_in_front_never_owns_the_sheet() {
        let main = window(10, OURS, NSH_WINDOW_CLASS, true, false, main_title());
        let preview = window(11, OURS, NSH_WINDOW_CLASS, true, false, PREVIEW_TITLE);
        // In front: the list decides, and the main window matches by title.
        assert_eq!(
            pick(Some(&preview), &[preview.clone(), main.clone()]),
            Some(10)
        );
        // In the list beside the main window: it does not count, so the main window is the one match.
        assert_eq!(pick(None, &[main.clone(), preview.clone()]), Some(10));
        // Only the preview: no window has the title, so none and no prompt.
        assert_eq!(pick(Some(&preview), std::slice::from_ref(&preview)), None);
        // A title that only starts with the main title is not it.
        let near_title = format!("{} - Juana Santos", main_title());
        let near = window(15, OURS, NSH_WINDOW_CLASS, true, false, &near_title);
        assert_eq!(pick(Some(&near), std::slice::from_ref(&near)), None);
    }

    #[test]
    fn each_verification_result_maps_to_one_answer() {
        assert_eq!(map_result(0), OwnerCheckResult::Verified); // Verified
        assert_eq!(map_result(6), OwnerCheckResult::Cancelled); // Canceled
        assert_eq!(map_result(5), OwnerCheckResult::LockedOut); // RetriesExhausted
        for stays_on_the_page in [1, 2, 3, 4, 99, -1] {
            // DeviceNotPresent, NotConfiguredForUser, DisabledByPolicy, DeviceBusy, anything unknown.
            assert_eq!(map_result(stays_on_the_page), OwnerCheckResult::Unavailable);
        }
    }

    #[test]
    fn only_the_current_session_lock_flag_is_a_screen_lock() {
        assert!(session_info_locks(SESSION_FLAG_LOCKED));
        assert!(!session_info_locks(SESSION_FLAG_UNLOCKED));
        assert!(!session_info_locks(SESSION_FLAG_UNKNOWN));
        assert!(!session_info_locks(99));
    }

    #[test]
    fn only_session_lock_and_unlock_messages_change_the_notified_state() {
        assert_eq!(session_message_locks(7), Some(true));
        assert_eq!(session_message_locks(8), Some(false));
        assert_eq!(session_message_locks(0), None);
        assert_eq!(session_message_locks(99), None);
    }

    /// The silence warning is due once twenty retries fail (about five seconds) and stays due after: the
    /// warned-once flag, not the counter, keeps it to one line. No window is needed to reach it.
    #[test]
    fn the_silence_warning_is_due_from_five_seconds_of_failures_on() {
        assert!(!silence_warn_due(0));
        assert!(!silence_warn_due(19));
        assert!(silence_warn_due(20));
        assert!(silence_warn_due(21));
        assert!(silence_warn_due(400));
    }

    #[test]
    fn the_first_screen_lock_read_is_the_baseline_and_each_change_counts() {
        assert_eq!(screen_lock_count_step(0, None, false), (0, false));
        assert_eq!(screen_lock_count_step(0, Some(false), false), (0, false));
        assert_eq!(screen_lock_count_step(0, Some(false), true), (1, true));
        assert_eq!(screen_lock_count_step(1, Some(true), false), (2, false));
    }

    #[test]
    fn every_delivered_screen_lock_message_counts_even_before_a_query_baseline() {
        assert_eq!(screen_lock_event_step(0, true), (1, true));
        assert_eq!(screen_lock_event_step(1, false), (2, false));
    }

    #[test]
    fn not_available_or_no_window_never_asks() {
        let mut asked = false;
        assert_eq!(
            decide(
                || false,
                || Some(10),
                |_| {
                    asked = true;
                    OwnerCheckResult::Verified
                }
            ),
            OwnerCheckResult::Unavailable
        );
        assert_eq!(
            decide(
                || true,
                || None,
                |_| {
                    asked = true;
                    OwnerCheckResult::Verified
                }
            ),
            OwnerCheckResult::Unavailable
        );
        assert!(!asked);
    }

    #[test]
    fn available_with_a_window_asks_with_that_window() {
        assert_eq!(
            decide(
                || true,
                || Some(10),
                |hwnd| map_result(if hwnd == 10 { 0 } else { 6 })
            ),
            OwnerCheckResult::Verified
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_numbers_match_the_windows_crate() {
        use ::windows::Security::Credentials::UI::{
            UserConsentVerificationResult, UserConsentVerifierAvailability,
        };
        use ::windows::Win32::System::RemoteDesktop::{
            WTS_SESSIONSTATE_LOCK, WTS_SESSIONSTATE_UNKNOWN, WTS_SESSIONSTATE_UNLOCK,
        };
        use ::windows::Win32::UI::WindowsAndMessaging::{WTS_SESSION_LOCK, WTS_SESSION_UNLOCK};
        assert_eq!(UserConsentVerifierAvailability::Available.0, AVAILABLE);
        assert_eq!(WTS_SESSIONSTATE_LOCK as i32, SESSION_FLAG_LOCKED);
        assert_eq!(WTS_SESSIONSTATE_UNLOCK as i32, SESSION_FLAG_UNLOCKED);
        assert_eq!(WTS_SESSIONSTATE_UNKNOWN as i32, SESSION_FLAG_UNKNOWN);
        assert_eq!(WTS_SESSION_LOCK, SESSION_LOCK_MESSAGE);
        assert_eq!(WTS_SESSION_UNLOCK, SESSION_UNLOCK_MESSAGE);
        assert_eq!(UserConsentVerificationResult::Verified.0, VERIFIED);
        assert_eq!(
            UserConsentVerificationResult::RetriesExhausted.0,
            RETRIES_EXHAUSTED
        );
        assert_eq!(UserConsentVerificationResult::Canceled.0, CANCELED);
        // DeviceBusy stays on the page (Unavailable): pinned so a renumbering would show.
        assert_eq!(UserConsentVerificationResult::DeviceBusy.0, 4);
        assert_eq!(
            map_result(UserConsentVerificationResult::DeviceBusy.0),
            OwnerCheckResult::Unavailable
        );
    }

    /// `lock_window` on real windows: one visible, unowned `NshWindow` of this process with the expected title is
    /// found; one with another title (as the print preview has) never is; a second one with the title makes the
    /// answer none unless it is in front. The windows sit off screen and are destroyed at the end.
    #[cfg(windows)]
    #[test]
    fn lock_window_finds_our_one_nsh_window_and_refuses_two() {
        use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use ::windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WINDOW_EX_STYLE,
            WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };
        use ::windows::core::{HSTRING, PCWSTR};

        unsafe extern "system" fn procedure(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: the default handling for a window of this test.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }

        let class = HSTRING::from(NSH_WINDOW_CLASS);
        let title = HSTRING::from("os_login test window");
        let other_title = HSTRING::from("os_login test preview");
        // SAFETY: a class and three windows of this test process, destroyed before it returns.
        unsafe {
            let instance = GetModuleHandleW(PCWSTR::null())
                .expect("module handle")
                .into();
            let description = WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: instance,
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            assert_ne!(
                RegisterClassW(&description),
                0,
                "the test registers an NshWindow class"
            );
            let make = |title: &HSTRING| {
                CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    PCWSTR(class.as_ptr()),
                    PCWSTR(title.as_ptr()),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    -32000,
                    -32000,
                    200,
                    100,
                    None,
                    None,
                    Some(instance),
                    None,
                )
                .expect("a test window")
            };
            let first = make(&title);
            // Our NshWindow with another title (as the print preview is) never qualifies, in front or not.
            let preview = make(&other_title);
            assert_eq!(
                os::lock_window("os_login test window"),
                Some(first.0 as isize)
            );
            assert_eq!(os::lock_window("no window has this title"), None);
            let second = make(&title);
            let both = os::lock_window("os_login test window");
            // Creating a window may bring it to the front; then the front one is the answer, by rule.
            let front = ::windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
            let expected = [first, second]
                .into_iter()
                .find(|window| *window == front)
                .map(|window| window.0 as isize);
            let _ = DestroyWindow(second);
            let _ = DestroyWindow(preview);
            let _ = DestroyWindow(first);
            assert_eq!(
                both, expected,
                "two of our NSH windows: the one in front, or none"
            );
        }
    }

    /// Real OS calls, outside the test-environment rule (this module has none of its own). Ignored in CI; run on a
    /// Devin Windows machine with `cargo test -p <app crate> os_login -- --ignored --nocapture`. On Server 2022 (no
    /// Hello) it prints `None` and `Unavailable`, with no prompt and no hang. Where Hello IS set up it prompts.
    #[cfg(windows)]
    #[test]
    #[ignore = "real OS calls; run by hand on a Windows machine"]
    fn real_windows_answers() {
        let started = std::time::Instant::now();
        let check = owner_check();
        let checked_in = started.elapsed();
        let window = os::lock_window(main_title());
        let proved = prove_owner("move your tax profiles to your Buwiz account", main_title());
        println!(
            "owner_check={check:?} ({checked_in:?}) lock_window={window:?} prove_owner={proved:?} total {:?}",
            started.elapsed()
        );
        if check == OwnerCheck::None {
            assert_eq!(
                proved,
                OwnerCheckResult::Unavailable,
                "no Hello: never a prompt"
            );
        }
    }

    /// A thread that is already single-threaded answers without WinRT, at once.
    #[cfg(windows)]
    #[test]
    fn an_sta_thread_answers_none_without_winrt() {
        use ::windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
        };
        std::thread::spawn(|| {
            // SAFETY: this fresh thread becomes STA, and is uninitialized before it ends.
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                    .ok()
                    .expect("STA")
            };
            let check = owner_check();
            let proved = prove_owner("move your tax profiles to your Buwiz account", main_title());
            unsafe { CoUninitialize() };
            assert_eq!(check, OwnerCheck::None);
            assert_eq!(proved, OwnerCheckResult::Unavailable);
        })
        .join()
        .expect("the STA thread");
    }
}
