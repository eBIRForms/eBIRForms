//! The export engine: the application menu as a `com.canonical.dbusmenu`
//! object on the session bus, the registrar watched, the window tied.
//! Ported from the fork's `global_menu.rs`, with the kit's internals
//! replaced by v0.8.0's public surface: the menu is read with the reactive
//! `application_menu()`, a click dispatches through
//! `choose_application_menu_item`, and the window comes from
//! `nsh_platform_linux::presenting_window` inside a main-thread task.

use std::{
    cell::{Cell, RefCell},
    sync::OnceLock,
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

/// KDE and no opt-out: whether to look for a Global Menu at all (asked
/// once per process).
fn wanted() -> bool {
    static ANSWER: OnceLock<bool> = OnceLock::new();
    *ANSWER.get_or_init(|| {
        rule(
            std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref(),
            std::env::var("NSH_GLOBAL_MENU").ok().as_deref(),
            || true,
        )
    })
}

/// Whether the registrar is on the bus: asked the first time, then
/// followed (`watch_registrar`).
fn registrar_up() -> bool {
    if let Some(up) = REGISTRAR_UP.with(|u| u.get()) {
        return up;
    }
    let up = bus().is_some_and(|bus| name_has_owner(&bus, REGISTRAR));
    REGISTRAR_UP.with(|u| u.set(Some(up)));
    watch_registrar();
    up
}

/// The Global Menu takes the application menu in this process now.
pub(crate) fn available() -> bool {
    #[cfg(test)]
    if let Some(rule) = TEST_RULE.with(|r| r.get()) {
        return rule && registrar_up();
    }
    wanted() && registrar_up()
}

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

thread_local! {
    static EXPORT: RefCell<Option<Export>> = const { RefCell::new(None) };
    /// The registrar is on the bus (`None`: not asked yet).
    static REGISTRAR_UP: Cell<Option<bool>> = const { Cell::new(None) };
    /// Each `RegisterWindow` call's own number.
    static NEXT_REGISTRATION: Cell<u64> = const { Cell::new(0) };
    /// The watcher is installed once per thread.
    static WATCHING: Cell<bool> = const { Cell::new(false) };
    /// Listeners of `active()` flips (`GlobalMenu.onChange`).
    static LISTENERS: RefCell<Vec<nsh_core::element::Callback<bool>>> =
        const { RefCell::new(Vec::new()) };
    /// The last answer reported to the listeners.
    static REPORTED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// The session bus of the export: `DBUS_SESSION_BUS_ADDRESS` in tests,
/// the user's in production — gio answers both.
fn bus() -> Option<gio::DBusConnection> {
    gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .map_err(|e| log::warn!("nsh-global-menu: no session bus: {e}"))
        .ok()
}

#[cfg(test)]
thread_local! {
    static TEST_RULE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Tests force the desktop rule.
#[cfg(test)]
pub(crate) fn set_test_rule(on: bool) {
    TEST_RULE.with(|r| r.set(Some(on)));
    REGISTRAR_UP.with(|u| u.set(None));
}

/// Tests place the menu without the reactive following.
#[cfg(test)]
pub(crate) fn replace_for_test() {
    replace();
}

/// `name` has an owner on `bus` (one round trip).
pub(crate) fn name_has_owner(bus: &gio::DBusConnection, name: &str) -> bool {
    bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&(name,).to_variant()),
        Some(glib::VariantTy::new("(b)").unwrap()),
        gio::DBusCallFlags::NONE,
        2000,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|reply| reply.child_value(0).get::<bool>())
    .unwrap_or(false)
}

/// Watches the registrar's name once per thread: a Global Menu widget
/// added or removed while the app runs moves the menu to the panel or
/// back to the window.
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

/// A Global Menu widget came or went: the menu is placed again.
pub(crate) fn registrar_changed(up: bool) {
    REGISTRAR_UP.with(|u| u.set(Some(up)));
    replace();
}

/// The export is up and its window tied: the panel shows the menu.
///
/// Consumers read this inside a component or an effect (the shell's
/// layout does), where a reactive runtime is entered: the lazy install of
/// the follower rides on it (`try_install`).
pub(crate) fn active() -> bool {
    try_install();
    available()
        && EXPORT.with(|e| {
            e.borrow().as_ref().is_some_and(|x| {
                x.tied
                    .as_ref()
                    .is_some_and(|(_, tie)| !matches!(tie, Tie::None))
            })
        })
}

/// Reports the answer of `active()` to the listeners when it flipped.
fn report() {
    let now = active();
    if REPORTED.with(|r| r.replace(Some(now))) == Some(now) {
        return;
    }
    LISTENERS.with(|listeners| {
        for listener in listeners.borrow().iter() {
            let _ = listener.call(now);
        }
    });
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

use std::sync::atomic::AtomicBool;

/// The app asked for the following (a listener or `follow` itself).
static WANT_FOLLOW: AtomicBool = AtomicBool::new(false);
/// The follower runs in the reactive graph.
static INSTALLED: AtomicBool = AtomicBool::new(false);

/// The probe of `try_global`: a reactive runtime is entered, else `None`.
#[derive(Default)]
struct RuntimeProbe;

/// Installs the follower when it is wanted, not yet running, and a
/// reactive runtime is entered here. The lazy half of [`follow`]:
/// `active()` is the read every consumer makes inside a component, so the
/// install lands there at the latest.
fn try_install() {
    use std::sync::atomic::Ordering;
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
}

/// The menu changed (or the reactive read first ran): export it anew.
fn set_menu(items: Vec<MenuItem>) {
    MENU.with(|m| *m.borrow_mut() = items);
    replace();
}

thread_local! {
    /// The application menu as last read, for re-placement when the
    /// registrar comes.
    pub(crate) static MENU: RefCell<Vec<MenuItem>> = const { RefCell::new(Vec::new()) };
}

/// Places the menu again: exported and tied while the registrar is there,
/// ended when it went.
pub(crate) fn replace() {
    let up = available();
    if !up {
        drop(EXPORT.with(|e| e.borrow_mut().take()));
        report();
        return;
    }
    let items = MENU.with(|m| m.borrow().clone());
    if items.is_empty() {
        // No menu: the export ends rather than publish an empty one.
        drop(EXPORT.with(|e| e.borrow_mut().take()));
        report();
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
    report();
}

/// Ties the presenting window to the export, unless it already is. The
/// window comes from the kit's public module hook, inside a main-thread
/// task (`presenting_window` answers only there).
fn tie_window() {
    #[cfg(test)]
    return;
    #[allow(unreachable_code)]
    nsh_core::prelude::run_on_main_thread(|| {
        let Some(window) = nsh_platform_linux::presenting_window() else {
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
        report();
    });
}

/// The registrar refused registration `number`: the window was never
/// tied after all — the export stays untied and `active()` is false.
/// A newer tie of the same window has a newer number and is left alone.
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
    report();
}

/// Registers the dbusmenu object on the session bus.
fn publish(entries: Vec<Entry>) -> Option<Export> {
    let bus = bus()?;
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

/// `action` was chosen in the panel: carried out exactly as the window's
/// menu bar carries it out (the kit's public entry), out of the bus call
/// since the app's function may change the menu.
fn dispatch(action: MenuAction) {
    glib::idle_add_local_once(move || {
        activate(&action);
    });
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
