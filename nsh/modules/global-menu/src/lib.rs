//! `nsh-global-menu`: the application menu in KDE Plasma's Global Menu,
//! as an NSH module (nshm). Linux only in effect — every API is inert on
//! every other target, so an app can describe the module while its dependency's
//! `"targets"` keeps it out of a non-Linux link.
//!
//! ```tsx
//! import { GlobalMenu } from "nsh-global-menu";
//!
//! if (await GlobalMenu.active()) {
//!   // the desktop's bar shows the menu: the window does not draw its own
//! }
//! ```
//!
//! The export is what the fork of NSH carried in the kit: the application
//! menu as a `com.canonical.dbusmenu` object on the session bus, the
//! window tied through `com.canonical.AppMenu.Registrar` on X11 and KWin's
//! `org_kde_kwin_appmenu` on Wayland, a click on the panel dispatched
//! exactly as the window's menu bar dispatches it. What the fork needed
//! inside the kit, v0.8.0 answers in public: the reactive
//! `application_menu()` reads the menu, `choose_application_menu_item`
//! carries a choice out, and `presenting_window()` hands the module the
//! window it belongs to.
//!
//! # Honest limits
//!
//! - `application_menu()` is the application's one menu, so a multi-window
//!   app exports one shared menu for whichever window is presenting. The
//!   fork's per-surface ownership cannot be rebuilt on public API;
//!   single-window apps (Buwiz Forms) are unaffected.
//! - The reactive following starts with `GlobalMenu.follow()` — call it
//!   once at app start (`GlobalMenu.onChange` implies it).

#[cfg(target_os = "linux")]
mod entries;
#[cfg(target_os = "linux")]
mod export;
#[cfg(target_os = "linux")]
mod tie;
#[cfg(target_os = "linux")]
mod tray;

use nsh_core::prelude::*;

/// The set apps import from `nsh-global-menu`.
#[native_module("nsh-global-menu")]
fn native(registry: &mut Registry) {
    registry.module::<GlobalMenu>();
    registry.module::<Tray>();
}

/// The application menu in the desktop's global menu bar.
#[module]
pub struct GlobalMenu;

#[module]
impl GlobalMenu {
    /// Whether the desktop shows this app's menu in its global bar for
    /// the app's window — the window then draws no menu bar of its own
    /// (replaces the fork's `Menu.inGlobalMenu()`).
    pub fn active() -> bool {
        #[cfg(target_os = "linux")]
        {
            export::active()
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }

    /// Whether a global menu bar is there to take the menu: KDE Plasma,
    /// no `NSH_GLOBAL_MENU=0` opt-out, and the registrar on the session
    /// bus.
    pub fn available() -> bool {
        #[cfg(target_os = "linux")]
        {
            export::available()
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }

    /// Follows the application menu into the global bar: call once at app
    /// start. Returns whether following is on (false off KDE or with the
    /// opt-out).
    pub fn follow(_cx: &mut ModuleCx) -> bool {
        #[cfg(target_os = "linux")]
        {
            export::follow();
            export::available()
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }

    /// `listener(true|false)` runs each time [`active`](Self::active)
    /// flips: the panel takes the menu or hands it back to the window.
    /// Registering the first listener starts the following.
    pub fn on_change(listener: Callback<bool>, _cx: &mut ModuleCx) {
        #[cfg(target_os = "linux")]
        export::on_change(listener);
        #[cfg(not(target_os = "linux"))]
        drop((listener, _cx));
    }
}

/// The system tray: only what the kit does not answer.
#[module]
pub struct Tray;

#[module]
impl Tray {
    /// Whether a system tray (a StatusNotifier host) is running.
    pub fn available() -> bool {
        #[cfg(target_os = "linux")]
        {
            tray::tray_available()
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;

#[cfg(all(test, not(target_os = "linux")))]
mod non_linux_tests {
    //! The crate still has a native-module root where it is inert: NSH's
    //! all-target describe build can call it, while every answer is false.

    use nsh_core::prelude::ModuleCx;

    #[test]
    fn the_native_module_root_describes_the_inert_set() {
        let registry = crate::__nsh_native_module();
        assert_eq!(registry.specifier(), Some("nsh-global-menu"));
        assert!(!crate::GlobalMenu::active());
        assert!(!crate::GlobalMenu::available());
        assert!(!crate::GlobalMenu::follow(&mut ModuleCx::default()));
        assert!(!crate::Tray::available());
    }
}
