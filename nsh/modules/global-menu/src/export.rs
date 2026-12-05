//! The export engine: the application menu as a `com.canonical.dbusmenu`
//! object on the session bus, the registrar watched, the window tied.
//! Ported from the fork's `global_menu.rs`, with the kit's internals
//! replaced by v0.8.0's public surface: the menu is read with the reactive
//! `application_menu()`, a click dispatches through
//! `choose_application_menu_item`, and the window comes from
//! `nsh_platform_linux::presenting_window` inside a main-thread task.
//!
//! # Threads (the load-bearing rule)
//!
//! glib's objects are affine to the thread that made them, and GIO
//! delivers a name watch's or a registered object's callbacks in the
//! thread-default main context of the thread that created them — with no
//! thread-default context pushed, the global default context, which is
//! the one GTK iterates on the UI thread. So every gio object, every
//! bus callback and every piece of export state lives on the PLATFORM'S
//! MAIN THREAD alone: the engine thread only reads the menu reactively,
//! posts the work over (`run_on_main_thread`), and answers the module's
//! reads out of shared atomics. `Export`, `MENU`, `REGISTRAR_UP`,
//! `WATCHING` and `NEXT_REGISTRATION` are main-thread locals, never
//! touched anywhere else — an engine-thread read of them (the first
//! version's `tie_window` read `EXPORT` inside its main-thread task)
//! sees an empty cell and the export silently never ties, while a watch
//! or method-call callback firing there would mutate a second, empty
//! life of the export.

use std::{
    cell::{Cell, RefCell},
    future::Future,
    pin::Pin,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    task::{Context, Poll, Waker},
};

use gtk4::{gio, glib, prelude::*};
use nsh_core::desktop::{MenuAction, MenuItem};

use crate::entries::{self, Entry};
use crate::tie::{Tie, tie_surface};

pub(crate) const REGISTRAR: &str = "com.canonical.AppMenu.Registrar";
pub(crate) const REGISTRAR_PATH: &str = "/com/canonical/AppMenu/Registrar";
/// Apart from a tray's menu (`/MenuBar`).
pub(crate) const MENU_PATH: &str = "/com/canonical/menu/nsh";

/// The rule: KDE, no opt-out, then (only then asked) the registrar.
pub(crate) fn rule(
    current_desktop: Option<&str>,
    opt_out: Option<&str>,
    registrar: impl FnOnce() -> bool,
) -> bool {
    if opt_out.is_some_and(|v| v.trim() == "0") {
        return false;
    }
    let kde = current_desktop.is_some_and(|d| {
        d.split(':')
            .any(|part| part.trim().eq_ignore_ascii_case("kde"))
    });
    kde && registrar()
}

/// KDE and an explicit opt-in: whether to run the export at all. On the
/// 0.8 line the export is OFF BY DEFAULT — nothing of it runs, not even
/// the bus query — unless the environment opts in (`NSH_GLOBAL_MENU=1`,
/// named in the module README), while the four faults of the follow-up
/// issue stand. Asked once per process in production; tests answer per
/// thread so the default-off proof and the bus tests can differ.
fn wanted() -> bool {
    #[cfg(not(test))]
    {
        static ANSWER: OnceLock<bool> = OnceLock::new();
        *ANSWER.get_or_init(wanted_from_env)
    }
    #[cfg(test)]
    {
        wanted_for_test()
    }
}

/// The environment's opt-in: `NSH_GLOBAL_MENU` set to an enabling value.
/// Any other or absent value — including the old opt-out `0` — is off.
fn opted_in_env() -> bool {
    std::env::var("NSH_GLOBAL_MENU").ok().is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// KDE as the environment reports it (the registrar half is answered
/// separately, so this is env-only and cheap on any thread).
fn kde_env() -> bool {
    rule(
        std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref(),
        None,
        || true,
    )
}

/// Production's one answer.
fn wanted_from_env() -> bool {
    opted_in_env() && kde_env()
}

/// The test answer: the halves read the thread's own rules, falling back
/// to the environment — so the default, with no test rule set, is the
/// production default: off.
#[cfg(test)]
fn wanted_for_test() -> bool {
    let opt_in = TEST_OPT_IN.with(|o| o.get()).unwrap_or_else(opted_in_env);
    let kde = TEST_RULE.with(|r| r.get()).unwrap_or_else(kde_env);
    opt_in && kde
}

// ---------- the shared answers (written on the main thread, read anywhere) ----------

/// The registrar's presence as the main thread last knew it:
/// 0 not asked yet, 1 up, 2 down.
static REGISTRAR_SHARED: AtomicU8 = AtomicU8::new(0);
/// The last computed `active()` answer.
static ACTIVE_SHARED: AtomicBool = AtomicBool::new(false);

/// Main-thread state changes worth a listener report: the engine's
/// notify task sleeps on this generation.
static FLIP: Flip = Flip::new();

/// A one-counter version of a condition variable for the engine's
/// report task: the main thread bumps the generation and wakes the
/// sleeping poll; the task re-reads the shared answers on the engine
/// thread, where the listeners live.
struct Flip {
    generation: std::sync::atomic::AtomicU64,
    waker: Mutex<Option<Waker>>,
}

impl Flip {
    const fn new() -> Self {
        Self {
            generation: std::sync::atomic::AtomicU64::new(0),
            waker: Mutex::new(None),
        }
    }

    /// The state changed (main thread): wake the report task.
    fn bump(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        if let Some(waker) = self.waker.lock().expect("flip lock").take() {
            waker.wake();
        }
    }

    fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Resolves once the generation passes `seen`; the new generation.
    fn after(&self, seen: u64) -> AfterFlip<'_> {
        AfterFlip { flip: self, seen }
    }
}

struct AfterFlip<'a> {
    flip: &'a Flip,
    seen: u64,
}

impl Future for AfterFlip<'_> {
    type Output = u64;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<u64> {
        let now = self.flip.generation();
        if now != self.seen {
            return Poll::Ready(now);
        }
        *self.flip.waker.lock().expect("flip lock") = Some(cx.waker().clone());
        // The bump may have landed between the read and the store.
        let now = self.flip.generation();
        if now != self.seen {
            Poll::Ready(now)
        } else {
            Poll::Pending
        }
    }
}

/// Writes the answers the engine reads, then wakes the report task.
/// Main thread only, after every mutation of the export's state.
fn publish_shared(active: bool, registrar_up: bool) {
    ACTIVE_SHARED.store(active, Ordering::SeqCst);
    REGISTRAR_SHARED.store(if registrar_up { 1 } else { 2 }, Ordering::SeqCst);
    FLIP.bump();
}

// ---------- main-thread state (never touched off the platform's main thread) ----------

thread_local! {
    static EXPORT: RefCell<Option<Export>> = const { RefCell::new(None) };
    /// The registrar is on the bus (`None`: not asked yet).
    static REGISTRAR_UP: Cell<Option<bool>> = const { Cell::new(None) };
    /// Each `RegisterWindow` call's own number.
    static NEXT_REGISTRATION: Cell<u64> = const { Cell::new(0) };
    /// The watcher is installed once per process.
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    /// The application menu as last posted, for re-placement when the
    /// registrar comes.
    static MENU: RefCell<Vec<MenuItem>> = const { RefCell::new(Vec::new()) };
    /// The presenting window seen while a surface-marked main-thread task ran.
    /// The registrar watch is delivered outside such a task, so a late
    /// registrar ties this remembered window.
    static PRESENTING: RefCell<Option<glib::WeakRef<gtk4::Window>>> = const { RefCell::new(None) };
    /// The asynchronous session-bus connection's state.
    static BUS: RefCell<Bus> = const { RefCell::new(Bus::New) };
}

/// The session-bus connection, made asynchronously on the main thread.
/// Startup never waits for it: a hung bus simply leaves the export down
/// and the window keeps its own menu row. The cancellable is kept while
/// the call is in flight.
enum Bus {
    New,
    Connecting { _cancellable: gio::Cancellable },
    Ready(gio::DBusConnection),
    Failed,
}

/// Starts the asynchronous bus connection when needed, and answers the
/// connection once it is ready. Main thread only.
fn bus_main() -> Option<gio::DBusConnection> {
    #[cfg(test)]
    BUS_CALLS.with(|c| c.set(c.get() + 1));
    enum Ask {
        Ready(gio::DBusConnection),
        Start(gio::Cancellable),
        Wait,
    }
    let ask = BUS.with(|b| {
        match &*b.borrow() {
            Bus::Ready(bus) => return Ask::Ready(bus.clone()),
            Bus::Connecting { .. } => return Ask::Wait,
            Bus::New | Bus::Failed => {}
        }
        let cancellable = gio::Cancellable::new();
        *b.borrow_mut() = Bus::Connecting {
            _cancellable: cancellable.clone(),
        };
        Ask::Start(cancellable)
    });
    let start = match ask {
        Ask::Ready(bus) => return Some(bus),
        Ask::Start(cancellable) => cancellable,
        Ask::Wait => return None,
    };
    gio::bus_get(gio::BusType::Session, Some(&start), move |answer| {
        let ready = answer.ok();
        BUS.with(|b| {
            *b.borrow_mut() = match &ready {
                Some(bus) => Bus::Ready(bus.clone()),
                None => Bus::Failed,
            };
        });
        if ready.is_some() {
            watch_registrar();
            main_replace();
        } else {
            publish_shared(false, false);
        }
    });
    None
}

/// The connected session bus, when the asynchronous connect finished.
fn bus_ready() -> Option<gio::DBusConnection> {
    BUS.with(|b| match &*b.borrow() {
        Bus::Ready(bus) => Some(bus.clone()),
        _ => None,
    })
}

/// Whether `name` is owned on the bus: a plain query, safe on any thread.
pub(crate) fn name_has_owner(bus: &gio::DBusConnection, name: &str) -> bool {
    bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&(name,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        1000,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|reply| reply.child_value(0).get::<bool>())
    .unwrap_or(false)
}

// ---------- engine-thread reads (the module's answers) ----------

/// Whether the registrar is on the bus: the shared answer, asked
/// directly the first time. The direct query is a plain synchronous
/// bus call, as `Tray.available` makes it; the watch on the main thread
/// keeps it true from then on.
fn registrar_present() -> bool {
    // Never connect or query the bus on the engine thread: startup must
    // not wait for a hung session bus. The main thread's asynchronous
    // connect and watch publish the answer here.
    REGISTRAR_SHARED.load(Ordering::SeqCst) == 1
}

/// The Global Menu takes the application menu in this process now.
pub(crate) fn available() -> bool {
    wanted() && registrar_present()
}

/// Whether the desktop shows the menu in its panel now: the shared
/// answer the main thread computes, cheap on every layout pass.
///
/// Consumers read this inside a component or an effect (the shell's
/// layout does), where a reactive runtime is entered: the lazy install of
/// the follower rides on it (`try_install`).
pub(crate) fn active() -> bool {
    try_install();
    available() && ACTIVE_SHARED.load(Ordering::SeqCst)
}

/// Reports the answer of `active()` to the listeners when it flipped.
/// Engine thread only: the listeners are engine-thread callbacks.
fn report() {
    let now = active();
    if REPORTED.with(|r| r.replace(Some(now))) == Some(now) {
        return;
    }
    LISTENERS.with(|listeners| {
        for listener in listeners.borrow().iter() {
            listener.post(now);
        }
    });
}

thread_local! {
    /// Listeners of `active()` flips (`GlobalMenu.onChange`).
    static LISTENERS: RefCell<Vec<nsh_core::element::Callback<bool>>> =
        const { RefCell::new(Vec::new()) };
    /// The last answer reported to the listeners.
    static REPORTED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Registers a listener of `active()` flips.
pub(crate) fn on_change(listener: nsh_core::element::Callback<bool>) {
    LISTENERS.with(|l| l.borrow_mut().push(listener));
    // The first listener starts the following, so the answer is live.
    follow();
}

/// Follows the application menu into the panel: the reactive read runs
/// again on each menu change, and the export follows.
///
/// The follower is a reactive effect, and `effect` may only run where a
/// reactive runtime is entered (the engine thread while components run);
/// a module function an app calls at evaluation time has none. So this
/// only records the want and tries the install: the first module call
/// made inside a component or effect scope (`active()` is read there by
/// the shell's layout) installs it. Called with no runtime anywhere this
/// is a no-op, never a panic.
pub(crate) fn follow() {
    use std::sync::atomic::Ordering;
    WANT_FOLLOW.store(true, Ordering::SeqCst);
    try_install();
}

use std::sync::atomic::AtomicBool as AtomicFlag;

/// The app asked for the following (a listener or `follow` itself).
static WANT_FOLLOW: AtomicFlag = AtomicFlag::new(false);
/// The follower runs in the reactive graph.
static INSTALLED: AtomicFlag = AtomicFlag::new(false);

/// The probe of `try_global`: a reactive runtime is entered, else `None`.
#[derive(Default)]
struct RuntimeProbe;

/// Installs the follower when it is wanted, not yet running, and a
/// reactive runtime is entered here. The lazy half of [`follow`]:
/// `active()` is the read every consumer makes inside a component, so the
/// install lands there at the latest.
fn try_install() {
    if !wanted() {
        return;
    }
    if !WANT_FOLLOW.load(Ordering::SeqCst) || INSTALLED.load(Ordering::SeqCst) {
        return;
    }
    // `try_global` answers None outside a reactive runtime; inside one the
    // probe is a single cached signal, made once per process.
    if nsh_core::element::try_global::<RuntimeProbe>().is_none() {
        return;
    }
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }
    nsh_core::element::reactive::effect(|| {
        let items = nsh_core::element::desktop::application_menu();
        set_menu(items);
    });
    // The report task: main-thread state changes (the registrar's watch,
    // a refused tie, the first tie itself) reach the listeners here, on
    // the engine thread where they live.
    nsh_core::prelude::spawn(async move {
        let mut seen = FLIP.generation();
        loop {
            seen = FLIP.after(seen).await;
            let _ = seen;
            report();
        }
    });
    // The click task: the panel's clicks arrive through PENDING_CLICKS and
    // are activated here, on the engine thread whose reactive graph owns
    // the menu handlers.
    nsh_core::prelude::spawn(async move {
        let mut seen = CLICKS.generation();
        loop {
            seen = CLICKS.after(seen).await;
            let _ = seen;
            for action in take_clicks() {
                activate(&action);
            }
        }
    });
}

/// The menu changed (or the reactive read first ran): hand it to the
/// main thread, where the export lives. Engine thread only.
fn set_menu(items: Vec<MenuItem>) {
    if !wanted() {
        return;
    }
    // The task runs after this turn's commit on the platform's main
    // thread; the menu data crosses inside the closure, never through a
    // shared cell either side could read half-written.
    nsh_core::prelude::run_on_main_thread(move || {
        if let Some(window) = nsh_platform_linux::presenting_window() {
            PRESENTING.with(|p| *p.borrow_mut() = Some(window.downgrade()));
        }
        MENU.with(|m| *m.borrow_mut() = items);
        main_replace();
    });
}

// ---------- the export itself (main thread only below) ----------

/// The menu while exported.
pub(crate) struct Export {
    bus: gio::DBusConnection,
    /// The dbusmenu object, unregistered when the export ends.
    registration: Option<gio::RegistrationId>,
    entries: Vec<Entry>,
    revision: u32,
    /// The window the menu is tied to, and how.
    tied: Option<(glib::WeakRef<gtk4::gdk::Surface>, Tie)>,
}

impl Drop for Export {
    fn drop(&mut self) {
        if let Some(id) = self.registration.take() {
            let _ = self.bus.unregister_object(id);
        }
    }
}

/// Whether the registrar is on the bus, asked and followed on the main
/// thread: the watch is installed with the first ask, on the thread whose
/// context delivers it.
fn registrar_up_main() -> bool {
    if let Some(up) = REGISTRAR_UP.with(|u| u.get()) {
        return up;
    }
    if bus_main().is_none() {
        return false;
    }
    // The watch itself delivers the initial state asynchronously. Asking
    // `NameHasOwner` here would be a synchronous bus round-trip on the GTK
    // main thread, so a bus that connected and then stopped answering would
    // still freeze the window.
    watch_registrar();
    false
}

/// Watches the registrar's name once per process: a Global Menu widget
/// added or removed while the app runs moves the menu to the panel or
/// back to the window. Installed on the main thread, so the callbacks
/// fire where the export's state lives.
fn watch_registrar() {
    if WATCHING.with(|w| w.replace(true)) {
        return;
    }
    gio::bus_watch_name(
        gio::BusType::Session,
        REGISTRAR,
        gio::BusNameWatcherFlags::NONE,
        |_, _, _| registrar_changed(true),
        |_, _| registrar_changed(false),
    );
}

/// A Global Menu widget came or went: the menu is placed again. Runs on
/// the main thread (the watch's context delivers there).
pub(crate) fn registrar_changed(up: bool) {
    REGISTRAR_UP.with(|u| u.set(Some(up)));
    main_replace();
}

/// Places the menu again: exported and tied while the registrar is there,
/// ended when it went. MAIN THREAD ONLY — every gio object and every
/// piece of export state is affine to this thread.
pub(crate) fn main_replace() {
    if !wanted() {
        return;
    }
    let up = registrar_up_main();
    if !up {
        drop(EXPORT.with(|e| e.borrow_mut().take()));
        publish_shared(false, false);
        return;
    }
    let items = MENU.with(|m| m.borrow().clone());
    if items.is_empty() {
        // No menu: the export ends rather than publish an empty one.
        drop(EXPORT.with(|e| e.borrow_mut().take()));
        publish_shared(false, true);
        return;
    }
    let entries = entries::number(&items);
    let made = EXPORT.with(|e| {
        let mut e = e.borrow_mut();
        if let Some(export) = e.as_mut() {
            export.entries = entries;
            export.revision += 1;
            let _ = export.bus.emit_signal(
                None,
                MENU_PATH,
                entries::MENU_INTERFACE,
                "LayoutUpdated",
                Some(&(export.revision, 0i32).to_variant()),
            );
            return true;
        }
        match publish(entries) {
            Some(export) => {
                *e = Some(export);
                true
            }
            None => false,
        }
    });
    if made {
        tie_window();
    }
    publish_shared(active_on_main(), true);
}

/// The export is up and its window tied: the panel shows the menu.
/// Main thread's own read of its own state.
fn active_on_main() -> bool {
    EXPORT.with(|e| {
        e.borrow().as_ref().is_some_and(|x| {
            x.tied
                .as_ref()
                .is_some_and(|(_, tie)| !matches!(tie, Tie::None))
        })
    })
}

/// Ties the presenting window to the export, unless it already is.
/// A menu post is a surface-marked task and answers `presenting_window`;
/// a late registrar watch is not, so it uses the window that task remembered.
fn tie_window() {
    let window = nsh_platform_linux::presenting_window()
        .or_else(|| PRESENTING.with(|p| p.borrow().as_ref().and_then(|window| window.upgrade())));
    let Some(window) = window else {
        return;
    };
    let Some(gdk_surface) = window.surface() else {
        return;
    };
    let (bus, done) = EXPORT.with(|e| {
        let e = e.borrow();
        let x = e.as_ref();
        let done = x
            .and_then(|x| x.tied.as_ref())
            .is_some_and(|(s, _)| s.upgrade().as_ref() == Some(&gdk_surface));
        (x.map(|x| x.bus.clone()), done)
    });
    let Some(bus) = bus else {
        return;
    };
    if done {
        return;
    }
    let registration = NEXT_REGISTRATION.with(|n| n.replace(n.get() + 1));
    let tie = tie_surface(&bus, &window, &gdk_surface, registration);
    EXPORT.with(|e| {
        if let Some(x) = e.borrow_mut().as_mut() {
            x.tied = Some((gdk_surface.downgrade(), tie));
        }
    });
}

/// The registrar refused registration `number`: the window was never
/// tied after all — the export stays untied and `active()` is false.
/// A newer tie of the same window has a newer number and is left alone.
/// Runs on the main thread (the registrar call's answer is delivered
/// where the call was made).
pub(crate) fn untie(number: u64) {
    EXPORT.with(|e| {
        let mut e = e.borrow_mut();
        if let Some(x) = e.as_mut()
            && let Some((_, tie)) = x.tied.as_mut()
            && matches!(tie, Tie::X11 { registration, .. } if *registration == number)
        {
            *tie = Tie::None;
        }
    });
    publish_shared(active_on_main(), registrar_up_main());
}

/// Registers the dbusmenu object on the session bus.
fn publish(entries: Vec<Entry>) -> Option<Export> {
    let bus = bus_ready()?;
    let info = gio::DBusNodeInfo::for_xml(entries::XML).ok()?;
    let interface = info.lookup_interface(entries::MENU_INTERFACE)?;
    let registration = bus
        .register_object(MENU_PATH, &interface)
        .method_call(|_, _, _, _, method, params, invocation| {
            // Every item an `EventGroup` clicked, in order (outside the
            // borrow: `clicks` reads the export too).
            let mut ids = Vec::new();
            let reply = EXPORT.with(|e| {
                let e = e.borrow();
                let (entries, revision) = e
                    .as_ref()
                    .map_or((&[][..], 0), |x| (&x.entries[..], x.revision));
                entries::dbusmenu_call(entries, revision, method, &params, &mut |id| ids.push(id))
            });
            for action in clicks(&ids) {
                dispatch(action);
            }
            invocation.return_value(reply.as_ref());
        })
        .property(|_, _, _, _, property| entries::menu_property(property))
        .build()
        .map_err(|e| log::warn!("nsh-global-menu: cannot export the menu: {e}"))
        .ok()?;
    Some(Export {
        bus,
        registration: Some(registration),
        entries,
        revision: 1,
        tied: None,
    })
}

/// What each clicked `id` runs, all resolved in one read of the export —
/// the menu the click saw, before the first one's carrying out can
/// replace it.
fn clicks(ids: &[i32]) -> Vec<MenuAction> {
    EXPORT.with(|e| {
        let e = e.borrow();
        let Some(x) = e.as_ref() else {
            return Vec::new();
        };
        ids.iter()
            .filter_map(|&id| {
                x.entries
                    .get(usize::try_from(id).ok()?.checked_sub(1)?)?
                    .action
                    .clone()
            })
            .collect()
    })
}

/// Panel clicks waiting for the engine thread. They cross as data through
/// this queue; the engine task drains and activates them where the
/// reactive graph and the menu handlers live.
static PENDING_CLICKS: Mutex<Vec<MenuAction>> = Mutex::new(Vec::new());
/// Wakes the engine's click task.
static CLICKS: Flip = Flip::new();

/// `action` was chosen in the panel. The bus method callback is on the
/// platform main thread, where the reactive graph must never be read, so
/// the click is only queued here; the engine-thread task installed with
/// the follower carries it out exactly as the window's menu bar does.
fn dispatch(action: MenuAction) {
    PENDING_CLICKS.lock().expect("clicks lock").push(action);
    CLICKS.bump();
}

/// Takes the queued clicks. Engine thread only in production.
fn take_clicks() -> Vec<MenuAction> {
    std::mem::take(&mut *PENDING_CLICKS.lock().expect("clicks lock"))
}

/// The one line the engine answers: the item chosen as if locally.
#[cfg(not(test))]
fn activate(action: &MenuAction) {
    nsh_core::element::desktop::choose_application_menu_item(action);
}

/// Tests record the activation instead: there is no engine to carry it
/// out, and the proof is that the click reached the dispatch.
#[cfg(test)]
fn activate(action: &MenuAction) {
    ACTIVATIONS.with(|a| a.borrow_mut().push(action.id));
}

#[cfg(test)]
thread_local! {
    pub(crate) static ACTIVATIONS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

#[cfg(test)]
thread_local! {
    static TEST_RULE: Cell<Option<bool>> = const { Cell::new(None) };
    static TEST_OPT_IN: Cell<Option<bool>> = const { Cell::new(None) };
    /// Every `bus()` reach, counted: the default-off proof asserts zero.
    static BUS_CALLS: Cell<u64> = const { Cell::new(0) };
}

/// Tests decide the KDE half of the rule.
#[cfg(test)]
pub(crate) fn set_test_rule(rule: bool) {
    TEST_RULE.with(|r| r.set(Some(rule)));
}

/// Tests decide the opt-in half; unset, the environment answers — whose
/// default is off.
#[cfg(test)]
pub(crate) fn set_test_opt_in(opt_in: bool) {
    TEST_OPT_IN.with(|o| o.set(Some(opt_in)));
}

/// The thread's `bus()` reaches so far.
#[cfg(test)]
pub(crate) fn bus_calls_for_test() -> u64 {
    BUS_CALLS.with(|c| c.get())
}

/// Tests drive the main-thread placement directly: the test thread is
/// the main thread's stand-in — it creates the gio objects and iterates
/// the default context itself, exactly the production discipline.
#[cfg(test)]
pub(crate) fn replace_for_test() {
    main_replace();
}

/// Tests post the menu the way the engine does, without an engine.
#[cfg(test)]
pub(crate) fn set_menu_for_test(items: Vec<MenuItem>) {
    MENU.with(|m| *m.borrow_mut() = items);
}

/// Tests drain the click queue as the engine's click task does. The bus
/// test's driving thread is the engine stand-in, so this never touches the
/// main thread's glib state.
#[cfg(test)]
pub(crate) fn run_clicks_for_test() {
    for action in take_clicks() {
        activate(&action);
    }
}
