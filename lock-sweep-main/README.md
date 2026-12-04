# lock-sweep handoff (main ec0c208b-era tree ff946410169225a181bd5641149e5b2b62175c13, rehearse/1070-on-batch10)

## Setup (drive.sh does all of it)
- Private `dbus-daemon --session` launched as the fake system bus: both `DBUS_SYSTEM_BUS_ADDRESS` and `DBUS_SESSION_BUS_ADDRESS` point at it, `XDG_SESSION_ID=e2elock`, `GSK_RENDERER=cairo`, `BIR_AUTH_BYPASS` unset, under `xvfb-run`.
- The app follows `org.freedesktop.login1.Session.Lock` on that bus; the lock is emitted for real: `dbus-send --system --type=signal /org/freedesktop/login1/session/e2elock org.freedesktop.login1.Session.Lock` — repeated every 2s once the first probe1 PNG lands.
- Run inside the buwiz-nsh-2404 docker container: `bash drive.sh <suite-file> <outname>`; suites validated with `python3 scripts/e2e check`.

## Rows so far (suite pattern: sign-in full, probe1 navigates + screenshots + wait_until owner-lock-page, probe2 probes one control)
- s01 setup-solo ("Who will use eBIRForms on this computer?"): owner-lock-page in front after lock; click setup-solo → target_gone. CLEAN.
- s02 helpdesk PIN step: owner-lock-page in front; click setup-pin-submit → target_gone. CLEAN.
- s03 recovery-key step: STALE. owner-lock-page renders, but the recovery-key page stays visible beneath it — the key characters readable without unlocking (see 010-lock-came-keyblurred.png, key redacted: this branch is public) — and a click on setup-key-done ("I wrote it down") was delivered_unverified after the lock, i.e. the control still takes input without the owner PIN.

## s03 exact steps up to the click
sign-in-mock-fresh (owner_pin=1357) → click setup-helpdesk → wait setup-pin-card → key digits 1,3,5,7 targeted at setup-root (PIN fields refuse typed input outside sign-in recipes) → click setup-pin-submit → wait setup-key-card → assert page-before (screenshot) → wait_until owner-lock-page 15s (lock-came screenshot) → lock fires → probe2: click setup-key-done → delivered_unverified.

## Not yet run (rows 4-11 of the conductor's list)
set-pin-first, biometric/computer-login offer (check existence on Linux), forgot-PIN panel (NOTE: lock-forgot on Linux only shows a note "PIN reset is not available…" — no reset-code panel found in LockPage.tsx), new-taxpayer, helpdesk client sign-in, Settings>Security, half-typed form, print preview.
