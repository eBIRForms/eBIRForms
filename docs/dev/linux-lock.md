# Linux screen-lock reporting: where it works and where it cannot

The app locks itself when the desktop session locks — where the system reports it.

## What the app follows

`logind`'s per-session `Lock` and `Unlock` signals (interface `org.freedesktop.login1.Session`) on the
sign-in's own session object, over the system D-Bus. The session object is
`/org/freedesktop/login1/session/<id>` with systemd's object-path escaping of `XDG_SESSION_ID`. Both signals
count: a notice lost while the screen was down must never leave filing data visible when the person comes
back, so any count change locks the app, and the owner PIN opens it again.

## Desktops that report it

Desktops whose lock goes through logind: GNOME (gnome-shell calls `loginctl lock-session`), KDE Plasma
since 5.16 (the locker locks the logind session), and any locker the distribution wires to
`loginctl lock-session` (the common pattern on sway, hyprland and the freedesktop-compliant lockers).

## The limit

* A locker that never tells logind — a bare `xss-lock`-less X11 locker, a compositor drawing its own lock
  without the logind call — reports nothing the app can follow. On such a desktop the screen lock does not
  lock the app. Close, hide and quit still lock, and suspending or waking locks through the wake count.
* A process started outside a logind session — over ssh, from a system service, in a container — has no
  `XDG_SESSION_ID`, so there is no session to follow and the app cannot lock on a screen lock there.
* Where there is no system D-Bus or no logind answering it (containers, minimal installs), the subscription
  ends quietly and nothing locks.

This is the limit the issue asks to have written down: on Linux the app locks on screen lock *where the
system reports it*, and the limit is this page where it does not.
