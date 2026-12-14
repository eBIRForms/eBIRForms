//! `Tray`'s one question the kit does not answer: whether a status
//! notifier watcher is there to take the tray icon. Upstream v0.8.0's tray
//! implements the `org.kde.StatusNotifierItem` side but exposes no
//! availability query, so the module carries it (the fork's
//! `tray_available`): the watcher `org.kde.StatusNotifierWatcher` on the
//! session bus.

use gtk4::gio;

const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// Whether a system tray (a StatusNotifier host) is running: the watcher
/// is on the session bus. Upstream's Tray has no equivalent; Buwiz Forms's
/// four `Tray.available` call sites move here.
pub(crate) fn tray_available() -> bool {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    crate::export::name_has_owner(&bus, WATCHER)
}
