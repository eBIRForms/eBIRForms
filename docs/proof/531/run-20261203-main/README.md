# Linux lock proof at main 30e95c1a (2026-12-03)

Mock-account mode only; invented account and PIN (1357). The app binary is built from main `30e95c1a` unchanged
(the suite's recipe files are not app code). Nothing reached a real account server, relay or the BIR.

## The session-lock signal (lock-suite-report.md, lock-linux-receipt.json)

`lock-suite-report.md`: `sign-in-mock-fresh` pass, `lock-linux` pass (2/2). The driver
(`docs/proof/531/drive-linux-lock.sh`) ran a private dbus-daemon as the system bus — a container has no logind —
and emitted `org.freedesktop.login1.Session.Lock` on `/org/freedesktop/login1/session/e2elock`, the session object
the app follows (`nsh/src/desktop.rs`). `lock-page-after-signal.png`: the owner lock page after the signal (step
s2, receipt ok). `unlocked-again.png`: the owner PIN opened it again and the app returned to the pre-lock screen
(s4). The container limit is the one `docs/dev/linux-lock.md` writes down: no real logind here, so the signal is
the driver's, on a bus standing in for the system bus.

## Close-and-reopen, PIN page first (reopen-receipt.json)

After the locked run's process ended, the app was relaunched on the kept device store with no account server
reachable at all (the mock was not running: a fully offline reopen). `reopen-pin-page-first.png`: the owner lock
page is the first thing up — step s1 passed 278 ms after the control plane answered, before any filing screen.
`reopen-unlocked.png`: the owner PIN opened it and the app returned to first-run setup where the locked run left
it. `owner-lock-pin` typing and the screenshots are gpui-agent driven; receipts alongside.
