# #1023 real KDE proof receipt

Environment: Ubuntu 24.04 pinned wrapper, Xvfb `:77`, private session bus `/run/user/1000/bus`, real `kwin_x11`, `plasmashell`, `kded5`; `org.kde.plasma.appmenu` in the panel. Build/run: `NSH_GLOBAL_MENU=1 XDG_CURRENT_DESKTOP=KDE`, branch `fix/1023-global-menu`, head `2e2dbaa8a`.

- Started with no `com.canonical.AppMenu.Registrar`; gpui-agent semantic tree had `locked-menu` (`Menu`) in the window.
- Loaded KDE's real registrar late with `busctl ... org.kde.kded5 loadModule appmenu`.
- The window menu row then disappeared from the semantic tree: `locked-menu` 1 -> 0 (`agent-before-registrar.json`, `agent-after-registrar.json`). This is the real `onChange` flip reaching JS/chrome.
- The real registrar answered `GetMenuForWindow 8388612` with `:1.57 /com/canonical/menu/nsh`, proving the late registrar tied the real window.
- A real dbusmenu `Event(6, "clicked")` for `Quit eBIRForms` made the linux host exit normally (`Linux (devin-box) disconnected`), proving a real panel click was queued and activated on the engine thread rather than aborting.
- Module tests in the Ubuntu 24.04 wrapper: 4/4 passed; production `cargo check` passed.

## Hung-bus proof, 2026-12-03

A controlled `dbus-daemon` on `unix:path=/run/user/1000/hungrealbus` was stopped with `SIGSTOP` three seconds after the linux-host process started, after GTK's own application registration but before the dev-server connection and window. With `NSH_GLOBAL_MENU=1` the dev server still connected and the eBIRForms window appeared. The same row with `NSH_GLOBAL_MENU` unset also connected and opened the window.

A harsher socket that accepts but never even answers is different: startup stops before this module, inside GTK/GLib. gdb of the exact branch binary with `NSH_GLOBAL_MENU` unset showed the main thread in `g_application_register -> g_bus_get_sync -> g_data_input_stream_read_line -> poll`, called from `nsh_platform_linux::app::run_app` (`crates/nsh-platform-linux/src/app.rs:814`). That platform registration is the remaining open box; it is outside `nsh/modules/global-menu`.
