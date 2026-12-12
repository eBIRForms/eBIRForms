//! The window tie: how the panel learns which window the exported menu
//! belongs to. On X11 the registrar's `RegisterWindow(xid, path)`;
//! on Wayland KWin's `org_kde_kwin_appmenu` protocol object binding the
//! `wl_surface` to the bus name and object path. Ported from the fork's
//! `global_menu.rs` — the mechanism is unchanged on Plasma 6.

use gtk4::{self as gtk, gdk, gio, glib, prelude::*};

use crate::export::{MENU_PATH, REGISTRAR, REGISTRAR_PATH};

/// How the window is tied to the menu (kept for as long as it is).
pub(crate) enum Tie {
    /// Held for its `Drop`, which releases KWin's appmenu object.
    Wayland(#[allow(dead_code)] wayland::Appmenu),
    /// The registrar's `RegisterWindow`; `Drop` takes it back
    /// (`UnregisterWindow`), so a handover frees the previous window.
    X11 {
        #[allow(dead_code)]
        xid: u32,
        #[allow(dead_code)]
        bus: gio::DBusConnection,
        /// This `RegisterWindow` call's own number: a refusal of an
        /// earlier registration must not undo this newer tie.
        #[allow(dead_code)]
        registration: u64,
    },
    /// Neither backend could (an unknown GDK backend): nothing shows.
    None,
}

impl Drop for Tie {
    fn drop(&mut self) {
        if let Tie::X11 { xid, bus, .. } = self {
            unregister_x11(bus, *xid);
        }
    }
}

/// Ties `window`'s surface to the menu exported on `bus`, numbered
/// `registration` so a late refusal undoes only its own tie.
pub(crate) fn tie_surface(
    bus: &gio::DBusConnection,
    window: &gtk::Window,
    surface: &gdk::Surface,
    registration: u64,
) -> Tie {
    if let Some(service) = bus.unique_name()
        && let Some(menu) = wayland::tie(window, surface, service.as_str(), MENU_PATH)
    {
        return Tie::Wayland(menu);
    }
    if let Some(xid) = x11_window(surface) {
        register_x11(bus, xid, registration);
        return Tie::X11 {
            xid,
            bus: bus.clone(),
            registration,
        };
    }
    log::warn!("nsh-global-menu: the window cannot be tied (neither Wayland nor X11)");
    Tie::None
}

/// The X11 window id of `surface`, on X11.
fn x11_window(surface: &gdk::Surface) -> Option<u32> {
    let surface = surface.downcast_ref::<gdk4_x11::X11Surface>()?;
    u32::try_from(surface.xid()).ok()
}

/// Tells the registrar which menu window `xid` has.
fn register_x11(bus: &gio::DBusConnection, xid: u32, registration: u64) {
    let Ok(path) = glib::variant::ObjectPath::try_from(MENU_PATH.to_owned()) else {
        return;
    };
    bus.call(
        Some(REGISTRAR),
        REGISTRAR_PATH,
        REGISTRAR,
        "RegisterWindow",
        Some(&(xid, path).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
        move |result| {
            if let Err(e) = result {
                log::warn!("nsh-global-menu: the registrar refused the window: {e}");
                crate::export::untie(registration);
            }
        },
    );
}

/// Tells the registrar window `xid` no longer has the menu.
fn unregister_x11(bus: &gio::DBusConnection, xid: u32) {
    bus.call(
        Some(REGISTRAR),
        REGISTRAR_PATH,
        REGISTRAR,
        "UnregisterWindow",
        Some(&(xid,).to_variant()),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
        |result| {
            if let Err(e) = result {
                // The registrar is gone half the times this runs (the
                // widget went, the export ended with it).
                log::debug!("nsh-global-menu: the window was not untied: {e}");
            }
        },
    );
}

/// KWin's `org_kde_kwin_appmenu`, on GTK's own Wayland connection.
mod wayland {
    use gdk4_wayland::{WaylandDisplay, WaylandSurface, prelude::*};
    use gtk4::{self as gtk, gdk, prelude::*};
    use wayland_client::{
        Connection, Dispatch, EventQueue, Proxy, QueueHandle,
        globals::{GlobalListContents, registry_queue_init},
        protocol::wl_registry,
    };
    use wayland_protocols_plasma::appmenu::client::{
        org_kde_kwin_appmenu::OrgKdeKwinAppmenu,
        org_kde_kwin_appmenu_manager::OrgKdeKwinAppmenuManager,
    };

    /// The objects that keep the window tied (dropped: released).
    pub(crate) struct Appmenu {
        _queue: EventQueue<State>,
        _manager: OrgKdeKwinAppmenuManager,
        menu: OrgKdeKwinAppmenu,
    }

    impl Drop for Appmenu {
        fn drop(&mut self) {
            self.menu.release();
        }
    }

    pub(crate) struct State;

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    wayland_client::delegate_noop!(State: ignore OrgKdeKwinAppmenuManager);
    wayland_client::delegate_noop!(State: ignore OrgKdeKwinAppmenu);

    /// Ties the window's `wl_surface` to `service` and `path`; None off
    /// Wayland or without KWin's appmenu global.
    pub(crate) fn tie(
        window: &gtk::Window,
        surface: &gdk::Surface,
        service: &str,
        path: &str,
    ) -> Option<Appmenu> {
        let display = WidgetExt::display(window)
            .downcast::<WaylandDisplay>()
            .ok()?;
        let surface = surface.downcast_ref::<WaylandSurface>()?;
        let wl_display = display.wl_display()?;
        let wl_surface = surface.wl_surface()?;
        let backend = wl_display.backend().upgrade()?;
        let connection = Connection::from_backend(backend);
        let (globals, mut queue) = registry_queue_init::<State>(&connection).ok()?;
        let handle = queue.handle();
        let manager: OrgKdeKwinAppmenuManager = globals.bind(&handle, 1..=2, ()).ok()?;
        let menu = manager.create(&wl_surface, &handle, ());
        menu.set_address(service.to_owned(), path.to_owned());
        queue.roundtrip(&mut State).ok()?;
        Some(Appmenu {
            _queue: queue,
            _manager: manager,
            menu,
        })
    }
}
