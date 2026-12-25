# nsh-global-menu

The application menu in KDE Plasma's Global Menu, as an NSH module. Linux only.

When the desktop runs a global menu bar (KDE Plasma with a Global Menu widget),
the app's menu leaves its window and shows in the bar, as KDE apps' menus do:
the module exports the application menu as a `com.canonical.dbusmenu` object on
the session bus, ties it to the app's window through the
`com.canonical.AppMenu.Registrar` on X11 and KWin's `org_kde_kwin_appmenu`
protocol on Wayland (Plasma 6 keeps both), and dispatches a click on the panel
exactly as the window's own menu bar dispatches it.

**On the 0.8 line the export is OFF by default**: nothing of it runs — not even
the session-bus query — unless the environment opts in with `NSH_GLOBAL_MENU=1`
(`true`/`yes`/`on` also enable; any other or absent value is off). The window
keeps its own menu row on KDE exactly as on every other desktop. The opt-in is
the 0.8 ruling while four follow-up faults (panel-click dispatch, listener
reporting, a late registrar's tie, the startup bus connect) are fixed on their
own issue; enabling it before then is for developing that fix.

## The kit API it needs

**None.** Everything this module does is built on upstream NSH v0.8.0's public
surface:

- `nsh_core::element::desktop::application_menu()` — the reactive read of the
  application menu (content, labels, shortcuts, enabled/checked state).
- `nsh_core::element::desktop::choose_application_menu_item(&MenuAction)` —
  activation of an item as if the user chose it in the window.
- `nsh_core::element::reactive::effect` — following the menu's changes.
- `nsh_platform_linux::presenting_window()` — the window to tie, inside
  `run_on_main_thread`.

One honest limit follows: `application_menu()` is the application's one menu,
so a multi-window app exports one shared menu for whichever window is
presenting. Single-window apps are unaffected.

## What it exports to the app

```tsx
import { GlobalMenu, Tray } from "nsh-global-menu";

// Once, at app start: follow the application menu into the global bar.
await GlobalMenu.follow();

// True when the desktop shows the menu in its bar for this app's window;
// the window should then NOT draw its own menu bar.
if (await GlobalMenu.active()) { /* … */ }

// True when a global menu bar is there to take the menu (KDE + registrar).
if (await GlobalMenu.available()) { /* … */ }

// Each time active() flips:
GlobalMenu.onChange((active) => { /* re-layout the chrome */ });

// True when a system tray host is running. Upstream's Tray implements the
// icon but has no availability query; this is the fork's Tray.available moved
// here, not duplicated kit code.
if (await Tray.available()) { /* … */ }
```

## How Buwiz Forms adds it

The module is carried in this repository, so no private or third repository is
needed to build the app. `nsh/nsh.json` points at it by path, with `"targets"`
so its Linux system dependencies link on Linux alone:

```json
{
  "dependencies": {
    "nsh-global-menu": { "path": "modules/global-menu", "targets": ["linux"] }
  }
}
```

The crate root also describes an inert module off Linux, so NSH's all-target
check/build can enumerate it cleanly.

Buwiz Forms moves from the fork's `Menu.inGlobalMenu()` to this module at two
call sites in its shell chrome:

- `nsh/shell/chrome.ts` (~line 26): `Menu.inGlobalMenu()` becomes
  `await GlobalMenu.active()` — the window hides its own menu bar when the
  panel shows the menu, and `GlobalMenu.onChange` re-runs the layout when the
  panel takes the menu or hands it back.
- `nsh/shell/desktop/actions.ts` (~line 48): `Tray.available()` becomes this module's availability query.

The fork's `Tray.available` calls (four in `nsh/shell`) become
`await Tray.available()` from this module; the tray itself stays upstream's.

## Tests

`cargo test` runs the export against a fake registrar and a dbusmenu client on
a **private** session bus (`dbus-daemon --session` spawned per test — the
user's bus is never touched): the exported tree equals the menu given, a click
from the bus reaches the activation, the registrar coming and going flips the
answers, and with no registrar the module is inactive. Headless: no display is
opened, so the tests run in CI on a plain Ubuntu machine.
