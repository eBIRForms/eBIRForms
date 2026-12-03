//! What bir-core needs from UIKit on iOS: the browser for the Buwiz sign-in, and the phone kept awake (with
//! background time asked for) while a send to the BIR is in flight. Both go to the main thread with
//! `DispatchQueue::main()`, from whichever thread bir-core calls them on: UIKit is main-thread only.
//!
//! The `open` crate cannot do the first here: on iOS it spawns a `uiopen` program, which an iOS app has none of and
//! may not start.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, msg_send};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSData, NSNotification, NSNotificationCenter, NSObjectProtocol, NSString, NSURL,
};
use objc2_quartz_core::CATransaction;
use objc2_ui_kit::{
    UIApplication, UIApplicationDidBecomeActiveNotification,
    UIApplicationDidEnterBackgroundNotification, UIApplicationState,
    UIApplicationWillResignActiveNotification, UIColor, UIImage, UIImageView,
    UISceneDidActivateNotification, UISceneDidEnterBackgroundNotification,
    UISceneWillDeactivateNotification, UIViewAutoresizing, UIViewContentMode, UIViewController,
    UIWindow, UIWindowLevelAlert, UIWindowScene,
};

/// `UIBackgroundTaskInvalid`.
const NO_TASK: usize = 0;

/// How long the sign-in waits for UIKit to say whether the browser opened.
const OPEN_WAIT: Duration = Duration::from_secs(10);
/// The longest time the app's own OS owner/biometric sheet may keep the privacy cover down.
const SYSTEM_PROOF_BOUND: Duration = Duration::from_secs(60);

/// The OS owner/biometric prompts still waiting for their answer. Their ids, so a prompt that finished before the
/// bound cannot be closed again by its timer, and a prompt whose reply never comes cannot stick the cover exception.
static OPEN_SYSTEM_PROOFS: Mutex<BTreeSet<u64>> = Mutex::new(BTreeSet::new());
static NEXT_SYSTEM_PROOF: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// The background task of the sends in flight (main thread only), or [`NO_TASK`].
    static TASK: Cell<usize> = const { Cell::new(NO_TASK) };
    /// The privacy window while the app is inactive or away (main thread only).
    static PRIVACY_WINDOW: RefCell<Option<Retained<UIWindow>>> = RefCell::new(None);
    /// The privacy window's logo image view (main thread only).
    static PRIVACY_LOGO: RefCell<Option<Retained<UIImageView>>> = RefCell::new(None);
    /// The notification registrations of the privacy cover (main thread only).
    static PRIVACY_OBSERVERS: RefCell<Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>> = RefCell::new(Vec::new());
}

/// The logo the native cover shows, the same asset the shell's cover draws.
const LOGO_PNG: &[u8] = include_bytes!("../assets/brand/buwiz-forms-logo.png");

/// Registers both hooks with bir-core. Called once, at process set-up.
pub(crate) fn install() {
    bir_core::platform::set_url_opener(open_url);
    bir_core::send_in_flight::set_hook(send_in_flight);
    if MainThreadMarker::new().is_some() {
        // SAFETY: on the main thread.
        unsafe { observe_privacy_lifecycle() };
    } else {
        DispatchQueue::main().exec_async(|| {
            // SAFETY: on the main thread.
            unsafe { observe_privacy_lifecycle() };
            // SAFETY: on the main thread.
            unsafe { prepare_privacy_cover() };
        });
    }
}

/// Marks one OS owner/biometric prompt as pending and answers its id. The cover must not sit over that system sheet;
/// the id's timer bounds the exception when LocalAuthentication never answers.
pub(crate) fn system_proof_begin() -> u64 {
    let id = NEXT_SYSTEM_PROOF.fetch_add(1, Ordering::Relaxed);
    OPEN_SYSTEM_PROOFS.lock().unwrap().insert(id);
    // A prompt can begin after willResignActive has already put the cover up (the first inactive edge can belong to
    // the system sheet itself). Take it down now; the observer will not put it back while this id is open.
    DispatchQueue::main().exec_async(|| {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let application = UIApplication::sharedApplication(mtm);
        if application.applicationState() == UIApplicationState::Active {
            hide_privacy_cover();
        }
    });
    let Ok(when) = DispatchTime::try_from(SYSTEM_PROOF_BOUND) else {
        return id;
    };
    let _ = DispatchQueue::main().after(when, move || system_proof_end(id));
    id
}

/// Closes one pending OS prompt. A reply after the bound is a no-op because its timer already closed the id.
pub(crate) fn system_proof_end(id: u64) {
    if !OPEN_SYSTEM_PROOFS.lock().unwrap().remove(&id) {
        return;
    }
    DispatchQueue::main().exec_async(|| {
        if system_proof_pending() {
            return;
        }
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let application = UIApplication::sharedApplication(mtm);
        if application.applicationState() == UIApplicationState::Background {
            // SAFETY: on the main thread.
            unsafe { show_privacy_cover(true) };
        }
    });
}

fn system_proof_pending() -> bool {
    !OPEN_SYSTEM_PROOFS.lock().unwrap().is_empty()
}

/// Watches the app's own lifecycle and puts the privacy cover up natively before a snapshot can be taken.
///
/// NSH sheets, dialogs and the system print sheet are modal presentations of their own; the shell's TSX cover is below
/// them. This window is above every presentation in the scene, is created synchronously at `willResignActive` (and again
/// at the background edge as a backstop), and stays prepared hidden while the app is active.
///
/// # Safety
/// Main thread only.
unsafe fn observe_privacy_lifecycle() {
    if PRIVACY_OBSERVERS.with(|observers| !observers.borrow().is_empty()) {
        return;
    }
    let block = RcBlock::new(move |note: NonNull<NSNotification>| {
        // SAFETY: a valid notification for the duration of the call; the names are immutable UIKit constants.
        let (active, background) = unsafe {
            let name = note.as_ref().name();
            (
                *name == *UIApplicationDidBecomeActiveNotification
                    || *name == *UISceneDidActivateNotification,
                *name == *UIApplicationDidEnterBackgroundNotification
                    || *name == *UISceneDidEnterBackgroundNotification,
            )
        };
        if active {
            // SAFETY: delivered on the main queue; the first activation prepares the hidden cover long before
            // a resignation edge can need it.
            unsafe { prepare_privacy_cover() };
            hide_privacy_cover();
        } else {
            // SAFETY: this block is delivered on the main queue. The system-proof exception ends at the background
            // edge: a suspended app's timer cannot run, and the switcher snapshot must still be the cover.
            unsafe { show_privacy_cover(!background) };
        }
    });
    // SAFETY: immutable UIKit notification names.
    let names = unsafe {
        [
            UIApplicationWillResignActiveNotification,
            UIApplicationDidEnterBackgroundNotification,
            UIApplicationDidBecomeActiveNotification,
            UISceneWillDeactivateNotification,
            UISceneDidActivateNotification,
            UISceneDidEnterBackgroundNotification,
        ]
    };
    let center = NSNotificationCenter::defaultCenter();
    PRIVACY_OBSERVERS.with(|slot| {
        let mut observers = slot.borrow_mut();
        for name in names {
            // SAFETY: the block only touches UIKit objects on the main queue it is delivered on, and the returned
            // observer is retained here so the registration stays alive for the process.
            observers.push(unsafe {
                center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
            });
        }
    });
}

/// Creates the hidden white logo cover window if it does not exist yet, and answers it.
///
/// # Safety
/// Main thread only.
unsafe fn privacy_cover_window() -> Option<Retained<UIWindow>> {
    if let Some(window) = PRIVACY_WINDOW.with(|window| window.borrow().clone()) {
        return Some(window);
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return None;
    };
    let application = UIApplication::sharedApplication(mtm);
    // The app has one scene; connectedScenes is the non-deprecated way to reach it. (keyWindow and windows are
    // deprecated for multi-scene apps.)
    let enumerator = unsafe { application.connectedScenes().objectEnumerator() };
    let mut scene = None;
    while let Some(candidate) = enumerator.nextObject() {
        if let Ok(window_scene) = candidate.downcast::<UIWindowScene>() {
            scene = Some(window_scene);
            break;
        }
    }
    let Some(scene) = scene else {
        tracing::warn!("privacy cover: the app has no window scene");
        return None;
    };
    let window = UIWindow::initWithWindowScene(UIWindow::alloc(mtm), &scene);
    // Above UIWindowLevelAlert, so presented sheets and alerts are below it too.
    // SAFETY: an immutable UIKit constant.
    window.setWindowLevel(unsafe { UIWindowLevelAlert } + 1.0);
    window.setUserInteractionEnabled(false);
    window.setHidden(true);

    let controller = UIViewController::init(UIViewController::alloc(mtm));
    if let Some(root) = controller.view() {
        root.setBackgroundColor(Some(&UIColor::whiteColor()));
        // SAFETY: the bytes are the compile-time logo asset and outlive the call; NSData copies them.
        let data = unsafe {
            NSData::dataWithBytes_length(LOGO_PNG.as_ptr() as *const c_void, LOGO_PNG.len())
        };
        if let Some(image) = UIImage::imageWithData_scale(&data, 1.0) {
            let logo = UIImageView::initWithImage(UIImageView::alloc(mtm), Some(&image));
            let bounds = window.bounds();
            let size = image.size();
            logo.setFrame(CGRect::new(
                CGPoint::new(
                    (bounds.size.width - size.width) / 2.0,
                    (bounds.size.height - size.height) / 2.0,
                ),
                CGSize::new(size.width, size.height),
            ));
            logo.setAutoresizingMask(
                UIViewAutoresizing::FlexibleLeftMargin
                    | UIViewAutoresizing::FlexibleRightMargin
                    | UIViewAutoresizing::FlexibleTopMargin
                    | UIViewAutoresizing::FlexibleBottomMargin,
            );
            logo.setContentMode(UIViewContentMode::Center);
            root.addSubview(&logo);
            PRIVACY_LOGO.with(|slot| {
                *slot.borrow_mut() = Some(logo.clone());
            });
        }
    }
    window.setRootViewController(Some(&controller));
    PRIVACY_WINDOW.with(|slot| {
        *slot.borrow_mut() = Some(window.clone());
    });
    Some(window)
}

/// Creates and lays out the hidden cover before the first resignation edge, so that edge only unhides it.
///
/// # Safety
/// Main thread only.
unsafe fn prepare_privacy_cover() {
    if let Some(window) = unsafe { privacy_cover_window() } {
        window.layoutIfNeeded();
        CATransaction::flush();
    }
}

/// Shows the prepared white logo cover over the scene's whole window hierarchy.
///
/// # Safety
/// Main thread only.
unsafe fn show_privacy_cover(except_system_proof: bool) {
    if except_system_proof && system_proof_pending() {
        return;
    }
    // SAFETY: the caller guarantees the main thread.
    let Some(window) = (unsafe { privacy_cover_window() }) else {
        return;
    };
    if !window.isHidden() {
        return;
    }
    window.setHidden(false);
    window.layoutIfNeeded();
    // Resignation and the snapshot are the same edge: flush the layer transaction now, not on the next runloop turn.
    CATransaction::flush();
}

/// Takes the privacy window down once the app is active again. The window stays prepared for the next edge.
fn hide_privacy_cover() {
    let window = PRIVACY_WINDOW.with(|slot| slot.borrow().clone());
    if let Some(window) = window {
        window.setHidden(true);
    }
}

/// Opens `url` (already checked by bir-core) in the system browser and answers whether UIKit opened it.
fn open_url(url: &str) -> Result<(), String> {
    let url = url.to_owned();
    if MainThreadMarker::new().is_some() {
        // SAFETY: on the main thread. Nothing can wait for the answer here: it comes on this thread, later.
        return unsafe { open_on_main(&url, None) };
    }
    let (tx, rx) = mpsc::channel::<bool>();
    DispatchQueue::main().exec_async(move || {
        // SAFETY: on the main thread.
        if let Err(error) = unsafe { open_on_main(&url, Some(tx)) } {
            tracing::warn!(%error, "sign-in: the browser did not open");
        }
    });
    match rx.recv_timeout(OPEN_WAIT) {
        Ok(true) => Ok(()),
        Ok(false) => Err("iOS did not open the browser.".into()),
        Err(_) => Err("iOS did not say whether the browser opened.".into()),
    }
}

/// `UIApplication.shared.open(url, options: [:], completionHandler:)`. A sender dropped unanswered (an error here)
/// tells the waiting thread `false` at once.
///
/// # Safety
/// Main thread only.
unsafe fn open_on_main(url: &str, answer: Option<mpsc::Sender<bool>>) -> Result<(), String> {
    let address =
        NSURL::URLWithString(&NSString::from_str(url)).ok_or("Not a URL iOS can open.")?;
    // SAFETY: documented UIKit and Foundation API, on the main thread (the caller's contract). The completion block
    // runs once, on the main thread.
    unsafe {
        let application = shared_application().ok_or("UIKit has no application.")?;
        let options: Retained<AnyObject> = msg_send![
            AnyClass::get(c"NSDictionary").ok_or("Foundation is missing.")?,
            dictionary
        ];
        let done = RcBlock::new(move |opened: Bool| {
            if let Some(answer) = &answer {
                let _ = answer.send(opened.as_bool());
            }
        });
        let _: () = msg_send![&application, openURL: &*address, options: &*options, completionHandler: &*done];
    }
    Ok(())
}

/// bir-core's "send in flight" hook: hands the change to the main thread, in order (the main queue is serial).
fn send_in_flight(on: bool) {
    DispatchQueue::main().exec_async(move || {
        // SAFETY: on the main thread.
        unsafe { keep_awake(on) }
    });
}

/// On: the screen does not lock while the app is in front (`isIdleTimerDisabled`), and the app asks for background
/// time (`beginBackgroundTask`) so a send keeps going for a while if the person leaves the app. Off: both are given
/// back. When iOS ends the background time first, its expiration handler gives the task back (iOS ends an app that
/// keeps it); the send then stops with the app, and the queue decides what its outcome is.
///
/// # Safety
/// Main thread only.
unsafe fn keep_awake(on: bool) {
    // SAFETY: documented UIKit API, on the main thread (the caller's contract).
    unsafe {
        let Some(application) = shared_application() else {
            tracing::warn!("send in flight: UIKit has no application");
            return;
        };
        let _: () = msg_send![&application, setIdleTimerDisabled: on];
        if on {
            if TASK.get() != NO_TASK {
                return;
            }
            let name = NSString::from_str("Sending a return to the BIR");
            let expired = RcBlock::new(background_time_expired);
            let task: usize = msg_send![&application, beginBackgroundTaskWithName: &*name, expirationHandler: &*expired];
            TASK.set(task);
        } else {
            end_task();
        }
    }
}

/// The background task's expiration handler: iOS calls it on the main thread.
fn background_time_expired() {
    tracing::warn!("send in flight: iOS ended the background time before the send finished");
    // SAFETY: iOS calls the expiration handler on the main thread.
    unsafe { end_task() };
}

/// Gives the background task back, if there is one.
///
/// # Safety
/// Main thread only.
unsafe fn end_task() {
    let task = TASK.replace(NO_TASK);
    if task == NO_TASK {
        return;
    }
    // SAFETY: documented UIKit API, on the main thread (the caller's contract).
    unsafe {
        if let Some(application) = shared_application() {
            let _: () = msg_send![&application, endBackgroundTask: task];
        }
    }
}

/// `UIApplication.shared`.
///
/// # Safety
/// Main thread only.
unsafe fn shared_application() -> Option<Retained<AnyObject>> {
    // SAFETY: documented UIKit getter, on the main thread (the caller's contract).
    unsafe { msg_send![AnyClass::get(c"UIApplication")?, sharedApplication] }
}
